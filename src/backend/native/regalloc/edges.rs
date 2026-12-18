//! Control-flow surgery around allocation: critical edges are split before
//! it, so every edge has a place for its moves, and blocks that only jump
//! are threaded away after it.
//!
//! An edge is critical when its source has several successors and its
//! target several predecessors; a move on it could go neither at the
//! source's end nor at the target's start. The selector already split the
//! edges that pass block arguments; this splits the rest of the
//! conditional ones and of a jump table's, placing each new block right
//! after its source, the fall-through target first. A computed `goto`'s
//! indirect jump has edges that cannot be split,
//! since an address names the target; the allocator keeps every value live
//! across them in one place instead.
//!
//! A landing pad's edge is never split: it leaves from the guarded call,
//! and the allocator keeps every value live along it in one place.
//!
//! After the rewrite, most of these blocks (and the selector's edge blocks
//! whose copies coalescing removed) hold nothing but a `jmp`. Branches to
//! them go straight to their target, and blocks no branch reaches any more
//! are dropped, keeping the layout of the rest. Then a `jmp` to a short
//! block that ends in a conditional branch, typically a loop's back edge
//! to its test, takes a copy of that block instead.

use crate::{
    backend::native::mir::{
        InstSource,
        MBlock,
        MFunction,
        MInst,
    },
    ir::Entity,
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Splits the critical edges of `func`'s conditional branches and jump
/// tables.
pub(super) fn split_critical_edges<'a>(func: &mut MFunction<'a>, arena: &'a Bump) {
    let blocks = func.blocks.len();
    let mut predecessors = ArenaVec::with_capacity_in(blocks, arena);
    predecessors.resize(blocks, 0_u32);
    // The entry is also entered from the caller.
    predecessors[0] = 1;
    for block in 0..blocks {
        for successor in func.successors(MBlock::new(block)) {
            predecessors[successor.index()] += 1;
        }
    }
    let mut inserted = ArenaVec::new_in(arena);
    let mut split = |block: usize, target: MBlock, func: &mut MFunction<'a>| {
        if predecessors[target.index()] < 2 {
            return target;
        }
        let edge = func.block(arena);
        func.blocks[edge.index()].insts.push(MInst::Jmp { target });
        if func.tracks_sources {
            func.blocks[edge.index()]
                .sources
                .push(InstSource::Allocator);
        }
        inserted.push((block, edge));
        edge
    };
    for block in 0..blocks {
        match func.blocks[block].insts.last() {
            | Some(&MInst::Jcc {
                cond,
                taken,
                not_taken,
            }) => {
                let not_taken = split(block, not_taken, func);
                let taken = split(block, taken, func);
                *func.blocks[block]
                    .insts
                    .last_mut()
                    .expect("the block ends in the branch") = MInst::Jcc {
                    cond,
                    taken,
                    not_taken,
                };
            },
            // A landing pad's edge leaves from the guarded call, where no
            // move can go, and every value live along it keeps one
            // location; only the normal edge is split.
            | Some(&MInst::Try { normal, unwind }) => {
                let normal = split(block, normal, func);
                *func.blocks[block]
                    .insts
                    .last_mut()
                    .expect("the block ends in the branch") = MInst::Try { normal, unwind };
            },
            // A table entry names its block, so the entries of an edge
            // can name a block made for it.
            | Some(&MInst::JmpTable { table, .. }) =>
                for index in 0..func.tables[table as usize].targets.len() {
                    let target = func.tables[table as usize].targets[index];
                    func.tables[table as usize].targets[index] = split(block, target, func);
                },
            | _ => {},
        }
    }
    if inserted.is_empty() {
        return;
    }
    let mut order = ArenaVec::with_capacity_in(func.blocks.len(), arena);
    let mut next = 0;
    for block in 0..blocks {
        order.push(block);
        while next < inserted.len() && inserted[next].0 == block {
            order.push(inserted[next].1.index());
            next += 1;
        }
    }
    func.relayout(&order, arena);
}

/// Sends branches to blocks that hold only a `jmp` straight to its target
/// and drops the blocks nothing reaches any more. Blocks whose address is
/// taken stay.
pub(super) fn thread_jumps<'a>(func: &mut MFunction<'a>, arena: &'a Bump) {
    let blocks = func.blocks.len();
    let mut addressed = ArenaVec::with_capacity_in(blocks, arena);
    addressed.resize(blocks, false);
    addressed[0] = true;
    for &(_, block) in &func.labels {
        addressed[block.index()] = true;
    }
    for targets in &func.indirect {
        for &block in targets {
            addressed[block.index()] = true;
        }
    }
    // A landing pad's address is in the call-site table.
    for data in &func.blocks {
        if let Some(&MInst::Try { unwind, .. }) = data.insts.last() {
            addressed[unwind.index()] = true;
        }
    }
    let mut forward = ArenaVec::with_capacity_in(blocks, arena);
    forward.extend((0..blocks).map(MBlock::new));
    for block in 0..blocks {
        if let [MInst::Jmp { target }] = func.blocks[block].insts[..]
            && !addressed[block]
        {
            forward[block] = target;
        }
    }
    // Follow chains; a cycle of such blocks is an endless loop and stays.
    let ends = chain_ends(&forward, arena);
    let destination = |block: MBlock| ends[block.index()].unwrap_or(block);
    for data in &mut func.blocks {
        let Some(last) = data.insts.last_mut() else {
            continue;
        };
        match *last {
            | MInst::Jmp { target } =>
                *last = MInst::Jmp {
                    target: destination(target),
                },
            | MInst::Try { normal, unwind } =>
                *last = MInst::Try {
                    normal: destination(normal),
                    unwind,
                },
            | MInst::Jcc {
                cond,
                taken,
                not_taken,
            } => {
                let (taken, not_taken) = (destination(taken), destination(not_taken));
                *last = if taken == not_taken {
                    MInst::Jmp { target: taken }
                } else {
                    MInst::Jcc {
                        cond,
                        taken,
                        not_taken,
                    }
                };
            },
            | _ => {},
        }
    }
    for table in &mut func.tables {
        for target in &mut table.targets {
            *target = destination(*target);
        }
    }
    let mut reached = addressed;
    let mut work = ArenaVec::new_in(arena);
    work.extend((0..blocks).filter(|&block| reached[block]));
    while let Some(block) = work.pop() {
        for successor in func.successors(MBlock::new(block)) {
            if !reached[successor.index()] {
                reached[successor.index()] = true;
                work.push(successor.index());
            }
        }
    }
    if reached.iter().all(|&reached| reached) {
        return;
    }
    let mut order = ArenaVec::with_capacity_in(blocks, arena);
    order.extend((0..blocks).filter(|&block| reached[block]));
    func.relayout(&order, arena);
}

/// Where the chain of `forward` links from each block ends: the first block
/// that links to itself, or `None` when the chain runs into a cycle. Each
/// block is walked once, and a walk stops at a block already resolved, so
/// `n` jump-only blocks in a row (as many `case` labels on one statement
/// make) cost `n` steps rather than `n` per branch to them.
fn chain_ends<'a>(forward: &[MBlock], arena: &'a Bump) -> ArenaVec<'a, Option<MBlock>> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        Unvisited,
        OnPath,
        Resolved(Option<MBlock>),
    }
    let mut state = ArenaVec::with_capacity_in(forward.len(), arena);
    state.resize(forward.len(), State::Unvisited);
    let mut path = ArenaVec::new_in(arena);
    for start in 0..forward.len() {
        let mut current = start;
        let end = loop {
            match state[current] {
                | State::Resolved(end) => break end,
                // Back on the walk's own path: a cycle.
                | State::OnPath => break None,
                | State::Unvisited => {},
            }
            let next = forward[current].index();
            if next == current {
                break Some(MBlock::new(current));
            }
            state[current] = State::OnPath;
            path.push(current);
            current = next;
        };
        // The block the chain ends at links to itself.
        if state[current] == State::Unvisited {
            state[current] = State::Resolved(end);
        }
        for block in path.drain(..) {
            state[block] = State::Resolved(end);
        }
    }
    let mut ends = ArenaVec::with_capacity_in(forward.len(), arena);
    ends.extend(state.iter().map(|&state| match state {
        | State::Resolved(end) => end,
        | State::Unvisited | State::OnPath => unreachable!("every block is resolved"),
    }));
    ends
}

/// The most instructions a block may have to be copied over a `jmp` to it.
const DUPLICATED: usize = 8;

/// Replaces each `jmp` to a short block that ends in a conditional branch
/// by a copy of that block, unless the jump falls through to it anyway. A
/// loop whose test is at the top then branches back from its bottom on the
/// copied test instead of jumping to the top and testing there (loop
/// rotation), and an `if` that joins before another test branches on it
/// directly. The copied instructions use allocated registers only, so the
/// copy computes what the jump's target did; blocks with calls stay.
///
/// A copy pays off when its branch can fall through to the next block, or
/// when the jump is a loop's back edge and one target is the loop's body:
/// the branch then takes that edge, and the `jmp` to the other target runs
/// once, when the loop exits. Any other copy would end in a `jcc` and a
/// `jmp`, as many jumps as it replaced.
pub(super) fn duplicate_tests<'a>(func: &mut MFunction<'a>, arena: &'a Bump) {
    let mut copy = ArenaVec::new_in(arena);
    let mut sources = ArenaVec::new_in(arena);
    for block in 0..func.blocks.len() {
        let Some(&MInst::Jmp { target }) = func.blocks[block].insts.last() else {
            continue;
        };
        let insts = &func.blocks[target.index()].insts;
        let Some(&MInst::Jcc {
            cond,
            taken,
            not_taken,
        }) = insts.last()
        else {
            continue;
        };
        let next = MBlock::new(block + 1);
        let falls = taken == next || not_taken == next;
        // The loop's body, when the jump is a loop's back edge: the jump's
        // own block, or else the one target that lies between the copied
        // test and the jump.
        let header = target.index();
        let inside = |to: MBlock| header <= to.index() && to.index() <= block;
        let body = if taken.index() == block || not_taken.index() == block {
            Some(MBlock::new(block))
        } else {
            match (inside(taken), inside(not_taken)) {
                | (true, false) => Some(taken),
                | (false, true) => Some(not_taken),
                | _ => None,
            }
        };
        if target.index() == block + 1
            || target.index() == block
            || insts.len() > DUPLICATED
            || !(falls || body.is_some())
            || insts
                .iter()
                .any(|inst| matches!(inst, MInst::Call { .. } | MInst::SjljSetjmp { .. }))
        {
            continue;
        }
        copy.clear();
        copy.extend_from_slice(insts);
        sources.clear();
        sources.extend_from_slice(&func.blocks[target.index()].sources);
        if !falls && body == Some(not_taken) {
            *copy.last_mut().expect("the copy ends in the branch") = MInst::Jcc {
                cond:      cond.negated(),
                taken:     not_taken,
                not_taken: taken,
            };
        }
        let data = &mut func.blocks[block];
        _ = data.insts.pop();
        data.insts.extend_from_slice(&copy);
        // The copied test keeps the line of the loop's condition.
        _ = data.sources.pop();
        data.sources.extend_from_slice(&sources);
    }
}
