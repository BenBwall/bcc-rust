//! Copy coalescing: joins the two registers of a copy into one interval
//! when their live ranges do not overlap, so the copy becomes a move
//! between a register and itself, which the rewrite deletes.
//!
//! Copies come from the selector's two-address forms (`mov d, a; add d,
//! b`), from block arguments, and from aliases. Copies in deeper loops are
//! joined first, since they cost the most. A join is a union: the
//! representative's interval absorbs the other's ranges and uses, and
//! later candidates test against the union, so no two joined registers are
//! ever live at once (Chaitin's aggressive coalescing over live ranges,
//! without value-based interference).
//!
//! A union's ranges are kept as a few sorted runs while coalescing goes on
//! ([`Union`]), and its uses are merged once at the end, so a register
//! that absorbs a short interval in every block of a long function (the
//! value a `switch` multiplies in each of its cases) costs time in
//! proportion to the function, not to its square. The lists that come out
//! are what merging each join at once would give: the union of the
//! positions, ranges that touch joined and each position once.

use super::{
    intervals::{
        Interval,
        Range,
        next_intersection,
        push_range,
    },
    liveness::contains,
};
use crate::{
    backend::native::mir::{
        MFunction,
        MInst,
        Operand,
        Reg,
        VReg,
        Width,
    },
    ir::Entity,
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Joins copy-related registers of `func` whose intervals do not overlap;
/// returns each register's representative. A joined register's interval
/// is left empty. The registers in the set `pinned`, which are live across
/// a call that may return twice, join nothing.
pub(super) fn coalesce<'a>(
    func: &MFunction<'_>,
    intervals: &mut [Interval<'a>],
    depth: &[u32],
    pinned: &[u64],
    arena: &'a Bump,
) -> ArenaVec<'a, VReg> {
    let mut candidates = ArenaVec::new_in(arena);
    for (block, data) in func.blocks.iter().enumerate() {
        for inst in &data.insts {
            if let MInst::Mov {
                width: Width::B64,
                dst: Reg::Virt(dst),
                src: Operand::Reg(Reg::Virt(src)),
            }
            | MInst::XMov {
                width: Width::B64,
                dst: Reg::Virt(dst),
                src: Operand::Reg(Reg::Virt(src)),
            } = *inst
                && !contains(pinned, dst)
                && !contains(pinned, src)
            {
                candidates.push((depth[block], dst, src));
            }
        }
    }
    // Deepest first; the sort is stable, so layout order breaks ties.
    candidates.sort_by_key(|&(depth, ..)| std::cmp::Reverse(depth));
    let mut parent = ArenaVec::with_capacity_in(intervals.len(), arena);
    parent.extend((0..intervals.len()).map(VReg::new));
    // The ranges of each representative that has absorbed another
    // register; the others' are their intervals' own.
    let mut unions = ArenaVec::with_capacity_in(intervals.len(), arena);
    unions.resize_with(intervals.len(), || Union::new(arena));
    // The uses of each register joined to another, merged into its
    // representative's at the end.
    let mut joined_uses = ArenaVec::new_in(arena);
    for &(_, dst, src) in &candidates {
        let (left, right) = (find(&mut parent, dst), find(&mut parent, src));
        if left == right
            || intervals[left.index()].class != intervals[right.index()].class
            || overlaps(
                unions[left.index()].runs(&intervals[left.index()]),
                unions[right.index()].runs(&intervals[right.index()]),
            )
        {
            continue;
        }
        // The lower register represents the union.
        let (keep, join) = if left < right {
            (left, right)
        } else {
            (right, left)
        };
        let class = intervals[join.index()].class;
        let joined = std::mem::replace(
            &mut intervals[join.index()],
            Interval::new(join, class, arena),
        );
        let kept = &mut intervals[keep.index()];
        if kept.hint.is_none() {
            kept.hint = joined.hint;
        }
        unions[keep.index()].start(kept, arena);
        let absorbed = std::mem::replace(&mut unions[join.index()], Union::new(arena));
        if absorbed.runs.is_empty() {
            unions[keep.index()].add(joined.ranges, arena);
        } else {
            for run in absorbed.runs {
                unions[keep.index()].add(run, arena);
            }
        }
        joined_uses.push((join, joined.uses, joined.weak));
        parent[join.index()] = keep;
    }
    for index in 0..parent.len() {
        let rep = find(&mut parent, VReg::new(index));
        parent[index] = rep;
    }
    for (index, union) in unions.iter().enumerate() {
        if !union.runs.is_empty() {
            intervals[index].ranges = union.flatten(arena);
        }
    }
    merge_uses(intervals, &parent, joined_uses, arena);
    parent
}

/// The representative of `vreg`, compressing the path to it.
fn find(parent: &mut [VReg], vreg: VReg) -> VReg {
    let mut root = vreg;
    while parent[root.index()] != root {
        root = parent[root.index()];
    }
    let mut node = vreg;
    while parent[node.index()] != root {
        let next = parent[node.index()];
        parent[node.index()] = root;
        node = next;
    }
    root
}

/// Whether two unions, each given as sorted runs of ranges, are live at a
/// common position. The search starts where the later one does, so a short
/// interval tests against a long one in time for the ranges they share,
/// not for all of the long one's.
fn overlaps(left: &[ArenaVec<'_, Range>], right: &[ArenaVec<'_, Range>]) -> bool {
    let start = |runs: &[ArenaVec<'_, Range>]| {
        runs.iter()
            .filter_map(|run| run.first())
            .map(|range| range.0)
            .min()
    };
    let (Some(left_start), Some(right_start)) = (start(left), start(right)) else {
        return false;
    };
    let from = left_start.max(right_start);
    left.iter().any(|a| {
        right
            .iter()
            .any(|b| next_intersection(a, b, from).is_some())
    })
}

/// Merges the uses of each register joined to another into its
/// representative's: each list is the representative's and its members'
/// positions, ascending, each once.
fn merge_uses<'a>(
    intervals: &mut [Interval<'a>],
    parent: &[VReg],
    mut joined: ArenaVec<'a, (VReg, ArenaVec<'a, u32>, ArenaVec<'a, u32>)>,
    arena: &'a Bump,
) {
    joined.sort_unstable_by_key(|&(join, ..)| parent[join.index()]);
    let mut members = &joined[..];
    while let Some(&(first, ..)) = members.first() {
        let rep = parent[first.index()];
        let count = members.partition_point(|&(join, ..)| parent[join.index()] == rep);
        let (group, rest) = members.split_at(count);
        members = rest;
        let interval = &mut intervals[rep.index()];
        interval.uses = union_of(
            &interval.uses,
            group.iter().map(|(_, uses, _)| &uses[..]),
            arena,
        );
        interval.weak = union_of(
            &interval.weak,
            group.iter().map(|(_, _, weak)| &weak[..]),
            arena,
        );
    }
}

/// The positions of `own` and of each of `others`, ascending, each once.
fn union_of<'a, 'l>(
    own: &[u32],
    others: impl Iterator<Item = &'l [u32]> + Clone,
    arena: &'a Bump,
) -> ArenaVec<'a, u32> {
    let mut all = ArenaVec::with_capacity_in(
        own.len() + others.clone().map(<[u32]>::len).sum::<usize>(),
        arena,
    );
    all.extend_from_slice(own);
    for other in others {
        all.extend_from_slice(other);
    }
    all.sort_unstable();
    all.dedup();
    all
}

/// The ranges of a representative that has absorbed another register, as
/// sorted runs of ranges whose union they are, longest first, each less
/// than half as long as the one before. Adding a run merges the shortest
/// runs while they break that rule, so a range is copied into a run at
/// least half again as long each time it moves and is moved a logarithmic
/// number of times; a run that starts after another ends is appended to it
/// instead, so joining intervals in layout order copies nothing.
struct Union<'a> {
    runs: ArenaVec<'a, ArenaVec<'a, Range>>,
}

impl<'a> Union<'a> {
    fn new(arena: &'a Bump) -> Self {
        Self {
            runs: ArenaVec::new_in(arena),
        }
    }

    /// The union's runs, or the interval's own ranges as the one run of a
    /// representative that has absorbed nothing.
    fn runs<'s>(&'s self, interval: &'s Interval<'a>) -> &'s [ArenaVec<'a, Range>] {
        if self.runs.is_empty() {
            std::slice::from_ref(&interval.ranges)
        } else {
            &self.runs
        }
    }

    /// Starts the union of `interval`'s representative from its own
    /// ranges, which move here, unless it already has.
    fn start(&mut self, interval: &mut Interval<'a>, arena: &'a Bump) {
        if self.runs.is_empty() {
            let own = std::mem::replace(&mut interval.ranges, ArenaVec::new_in(arena));
            self.add(own, arena);
        }
    }

    /// Adds the sorted ranges `run`, which overlap none of the union's.
    fn add(&mut self, run: ArenaVec<'a, Range>, arena: &'a Bump) {
        let Some(&(first, _)) = run.first() else {
            if self.runs.is_empty() {
                // An empty interval still makes a union of nothing.
                self.runs.push(run);
            }
            return;
        };
        let before = self
            .runs
            .iter_mut()
            .find(|other| other.last().is_none_or(|&(_, end)| end <= first));
        if let Some(other) = before {
            for &range in &run {
                push_range(other, range);
            }
        } else {
            self.runs.push(run);
        }
        // Merge neighbours, the runs sorted longest first, until each is
        // less than half as long as the one before.
        loop {
            self.runs
                .sort_unstable_by_key(|run| std::cmp::Reverse(run.len()));
            let Some(index) = (1..self.runs.len())
                .find(|&index| 2 * self.runs[index].len() >= self.runs[index - 1].len())
            else {
                return;
            };
            let shorter = self.runs.remove(index);
            let longer = std::mem::replace(&mut self.runs[index - 1], ArenaVec::new_in(arena));
            self.runs[index - 1] = merged(&[&longer[..], &shorter[..]], arena);
        }
    }

    /// The union's ranges in one sorted list, ranges that touch joined.
    fn flatten(&self, arena: &'a Bump) -> ArenaVec<'a, Range> {
        let mut runs = ArenaVec::with_capacity_in(self.runs.len(), arena);
        runs.extend(self.runs.iter().map(|run| &run[..]));
        merged(&runs, arena)
    }
}

/// The ranges of the sorted `runs`, which overlap one another nowhere,
/// in one sorted list, ranges that touch joined.
fn merged<'a>(runs: &[&[Range]], arena: &'a Bump) -> ArenaVec<'a, Range> {
    let mut list = ArenaVec::with_capacity_in(runs.iter().map(|run| run.len()).sum(), arena);
    let mut next = ArenaVec::with_capacity_in(runs.len(), arena);
    next.resize(runs.len(), 0_usize);
    loop {
        let earliest = (0..runs.len())
            .filter(|&run| next[run] < runs[run].len())
            .min_by_key(|&run| runs[run][next[run]].0);
        let Some(run) = earliest else {
            return list;
        };
        push_range(&mut list, runs[run][next[run]]);
        next[run] += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unions_join_ranges_that_touch_in_any_order() {
        let arena = Bump::new();
        let run = |ranges: &[Range]| {
            let mut run = ArenaVec::new_in(&arena);
            run.extend_from_slice(ranges);
            run
        };
        // The joined interval starts where the representative's last range
        // ends, and ends where its next one would start.
        let mut union = Union::new(&arena);
        union.add(run(&[(0, 4), (10, 20)]), &arena);
        union.add(run(&[(20, 30)]), &arena);
        assert_eq!(&union.flatten(&arena)[..], &[(0, 4), (10, 30)]);
        union.add(run(&[(6, 10)]), &arena);
        assert_eq!(&union.flatten(&arena)[..], &[(0, 4), (6, 30)]);
        // Ranges joined last to first, each before all the others, keep a
        // logarithmic number of runs and come out sorted.
        let mut union = Union::new(&arena);
        for at in (0..1000).rev() {
            union.add(run(&[(4 * at, 4 * at + 2)]), &arena);
        }
        assert!(union.runs.len() <= 10, "{} runs", union.runs.len());
        let ranges = union.flatten(&arena);
        assert_eq!(ranges.len(), 1000);
        assert!(ranges.windows(2).all(|pair| pair[0].1 < pair[1].0));
    }
}
