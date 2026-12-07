//! `switch`: a jump table for each dense run of cases, compares for the
//! rest.
//!
//! The cases are sorted as unsigned numbers of the scrutinee's width and
//! taken from the one after the widest gap between neighbours, counting
//! the gap from the highest case round to the lowest. From there every
//! case is a growing distance from the first, modulo the width, whichever
//! way the source read the scrutinee: a `signed char` switch over -3 to 3
//! is the run 253, 254, 255, 0, 1, 2, 3, and no dense run crosses the gap
//! the order starts after. A run of at least [`MIN_TABLE_CASES`] cases
//! whose table would have at most [`MAX_ENTRIES_PER_CASE`] entries for each
//! of them gets a table; the runs are found from the first case on, each
//! as long as it can be.
//!
//! A table's dispatch subtracts the run's first case from the scrutinee,
//! at the scrutinee's width, so that a value outside the run wraps to an
//! index above the table's last and one unsigned comparison finds it:
//!
//! ```text
//!     leal    -LOW(%scrutinee), %index    # or sub; movzbl/movzwl below 32 bits
//!     movl    %index, %index              # the index, zero-extended
//!     cmpl    $ENTRIES-1, %index
//!     ja      next                        # the next run, the compares, or the default
//!     leaq    .LJTI0_0(%rip), %table
//!     movslq  (%table,%index,4), %target
//!     addq    %table, %target
//!     jmpq    *%target
//! ```
//!
//! Each entry is the 32-bit distance of its block from the table, which
//! GCC and LLVM also write in position-independent code, so the table is
//! read-only data without relocations at load time. The comparison stays
//! even when the default block is `unreachable`: a scrutinee the program
//! promised not to have then stops at that block's `ud2` instead of
//! jumping through whatever follows the table. An `i128` index is the
//! difference of both halves (`sub`, `sbb`), in range when its high half
//! is zero and its low half within the table. A run whose cases all lead
//! to one block, with no gap, needs no table: the comparison branches to
//! that block.
//!
//! The cases no table took are compared one by one, in the order the IR
//! lists them, after the tables; on an `i128` each compares the low half
//! and then the high half. `-fno-jump-tables` leaves every case to that
//! chain ([`super::SelectOptions::jump_tables`]).

use core::ops::Range;

use super::{
    Selector,
    ValueKind,
    immediate,
    mask,
    op_width,
    width,
};
use crate::{
    backend::native::mir::{
        AluOp,
        Base,
        Cond,
        Index,
        JumpTable,
        MBlock,
        MInst,
        Mem,
        Operand,
        Reg,
        Width,
    },
    ir::{
        BlockCall,
        CaseList,
        Entity,
        Type,
        Value,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The fewest cases a jump table serves, LLVM's
/// `-min-jump-table-entries`; GCC's `case-values-threshold` is 5 on x86-64.
/// Below it a compare chain is as short as the bounds check and the load.
pub(in crate::backend::native) const MIN_TABLE_CASES: usize = 4;

/// The most entries a table has per case it serves: LLVM's
/// `-jump-table-density` of 10%. GCC lets a table grow to eight entries per
/// case when optimizing for speed (`jump-table-max-growth-ratio-for-speed`).
pub(in crate::backend::native) const MAX_ENTRIES_PER_CASE: u128 = 10;

/// A scrutinee: its register, and the high half of an `i128`.
type Scrutinee = (Reg, Option<Reg>);

/// The edge blocks one switch made for the edges that pass arguments, to
/// fill after it.
struct SwitchEdges<'s> {
    /// Each edge block with an edge it stands for.
    pending: ArenaVec<'s, (MBlock, BlockCall)>,
    /// For each of `pending`, the number of the one made before it for the
    /// same IR block, plus one; zero for the first. With
    /// [`Selector::switch_edges`] this finds an edge's block without
    /// looking through the others, however many blocks the switch reaches.
    earlier: ArenaVec<'s, u32>,
}

impl<'a> Selector<'a, '_, '_> {
    /// A `switch`: the tables of its dense runs, then a compare for each
    /// other case, ending in a jump to the default.
    pub(super) fn switch(&mut self, value: Value, default: BlockCall, cases: CaseList) {
        let ty = self.ty(value);
        let body = self.body;
        let wide = ty == Type::I128;
        let modulus = if wide {
            u128::MAX
        } else {
            u128::from(mask(ty))
        };
        let constant = match self.kind(value) {
            | ValueKind::Const(bits) if !wide => Some(u128::from(bits)),
            | ValueKind::Wide(bits) if wide => Some(bits),
            | _ => None,
        };
        if let Some(bits) = constant {
            let dest = body
                .switch_cases(cases)
                .find(|&(case, _)| case & modulus == bits)
                .map_or(default, |(_, dest)| dest);
            self.jump(dest);
            return;
        }
        let scrutinee = if wide {
            let (low, high) = self.pair(value);
            (low, Some(high))
        } else {
            (self.reg(value), None)
        };
        let mut all = ArenaVec::with_capacity_in(body.switch_cases(cases).len(), self.arena);
        all.extend(
            body.switch_cases(cases)
                .map(|(case, dest)| (case & modulus, dest)),
        );
        let mut edges = SwitchEdges {
            pending: ArenaVec::new_in(self.arena),
            earlier: ArenaVec::new_in(self.arena),
        };
        let mut tabled = ArenaVec::with_capacity_in(all.len(), self.arena);
        tabled.resize(all.len(), false);
        if self.jump_tables && all.len() >= MIN_TABLE_CASES {
            // The verifier refuses a case listed twice; of two, the chain
            // took the first, and so does this.
            let mut sorted = ArenaVec::with_capacity_in(all.len(), self.arena);
            sorted.extend((0..all.len()).map(|index| (all[index].0, index)));
            sorted.sort_unstable();
            sorted.dedup_by_key(|&mut (case, _)| case);
            let first = start_after_widest_gap(&sorted, modulus);
            sorted.rotate_left(first);
            let lowest = sorted[0].0;
            let mut offsets = ArenaVec::with_capacity_in(sorted.len(), self.arena);
            offsets.extend(
                sorted
                    .iter()
                    .map(|&(case, _)| case.wrapping_sub(lowest) & modulus),
            );
            for run in dense_runs(&offsets, self.arena) {
                let Ok(last) = i32::try_from(offsets[run.end - 1] - offsets[run.start]) else {
                    continue;
                };
                let table = self.table_entries(
                    &all,
                    &sorted[run.clone()],
                    &offsets[run.clone()],
                    default,
                    &mut edges,
                );
                self.dispatch(scrutinee, ty, sorted[run.start].0, last, table);
                for &(_, index) in &sorted[run] {
                    tabled[index] = true;
                }
            }
        }
        for (index, &(case, dest)) in all.iter().enumerate() {
            if !tabled[index] {
                let taken = self.switch_edge(dest, &mut edges);
                self.case_compare(scrutinee, ty, case, taken);
            }
        }
        let otherwise = self.switch_edge(default, &mut edges);
        self.emit(MInst::Jmp { target: otherwise });
        // The next switch starts with no edge blocks.
        for &(_, dest) in &edges.pending {
            let (block, _) = body.block_call(dest);
            self.switch_edges[block.index()] = 0;
        }
        self.fill_edges(&edges.pending);
    }

    /// Where the switch goes for an edge: the target itself, or one block
    /// for the copies of all its edges that pass those arguments to that
    /// target, recorded in `edges` to fill after the switch. (The verifier
    /// makes the edges from one terminator to one block pass the same
    /// arguments, so a target has one such block; textual IR that skips
    /// the verifier may give it more, which are chained.)
    fn switch_edge(&mut self, dest: BlockCall, edges: &mut SwitchEdges<'_>) -> MBlock {
        let body = self.body;
        let (block, args) = body.block_call(dest);
        if args.is_empty() {
            return self.target_block(dest);
        }
        if self.switch_edges.is_empty() {
            self.switch_edges.resize(self.block_map.len(), 0);
        }
        let latest = self.switch_edges[block.index()];
        let mut number = latest;
        while number != 0 {
            let (edge, other) = edges.pending[number as usize - 1];
            if body.block_call(other).1 == args {
                return edge;
            }
            number = edges.earlier[number as usize - 1];
        }
        let edge = self.func.block(self.arena);
        edges.pending.push((edge, dest));
        edges.earlier.push(latest);
        self.switch_edges[block.index()] =
            u32::try_from(edges.pending.len()).expect("edge blocks fit u32");
        edge
    }

    /// The table of the run `cases` (with `offsets` from the switch's
    /// first case): each case's block at its distance from the run's first
    /// case, and the default's in the gaps.
    fn table_entries(
        &mut self,
        all: &[(u128, BlockCall)],
        cases: &[(u128, usize)],
        offsets: &[u128],
        default: BlockCall,
        edges: &mut SwitchEdges<'_>,
    ) -> JumpTable<'a> {
        let length = usize::try_from(offsets[offsets.len() - 1] - offsets[0])
            .expect("the caller bounds the table")
            + 1;
        let mut targets = ArenaVec::new_in(self.arena);
        let otherwise = self.switch_edge(default, edges);
        let gap = self.table_target(&mut targets, otherwise);
        let mut entries = ArenaVec::with_capacity_in(length, self.arena);
        entries.resize(length, gap);
        for (&(_, index), &offset) in cases.iter().zip(offsets) {
            let block = self.switch_edge(all[index].1, edges);
            let entry =
                usize::try_from(offset - offsets[0]).expect("an entry lies within the table");
            entries[entry] = self.table_target(&mut targets, block);
        }
        // The next table starts with no targets.
        for &block in &targets {
            self.table_targets[block.index()] = 0;
        }
        JumpTable { targets, entries }
    }

    /// The index of `block` among the `targets` of the table being made,
    /// which it joins if it is not one yet. [`Selector::table_targets`]
    /// holds each machine block's index, so a table of as many blocks as
    /// cases is made in one pass.
    fn table_target(&mut self, targets: &mut ArenaVec<'a, MBlock>, block: MBlock) -> u32 {
        if self.table_targets.len() <= block.index() {
            self.table_targets.resize(self.func.blocks.len(), 0);
        }
        let number = &mut self.table_targets[block.index()];
        if *number == 0 {
            targets.push(block);
            *number = u32::try_from(targets.len()).expect("table targets fit u32");
        }
        *number - 1
    }

    /// The bounds check of the run whose first case is `lowest` and whose
    /// last is `last` further on, and the indirect jump through `table`,
    /// or a plain branch when every entry leads to one block. Leaves the
    /// current block where a scrutinee outside the run goes.
    fn dispatch(
        &mut self,
        scrutinee: Scrutinee,
        ty: Type,
        lowest: u128,
        last: i32,
        table: JumpTable<'a>,
    ) {
        let last = Operand::Imm(last);
        // The blocks are made in the order they are laid out, so that
        // each check falls through to the next step.
        let mut high_check = None;
        let index = match scrutinee {
            | (low, None) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "A case of a type of at most 64 bits is masked to it."
                )]
                let index = self.narrow_index(low, ty, lowest as u64);
                self.emit(MInst::Cmp {
                    width: op_width(ty),
                    lhs:   index,
                    rhs:   last,
                });
                index
            },
            | (low, Some(high)) => {
                let (low, high) = self.wide_index(low, high, lowest);
                let low_half = self.func.block(self.arena);
                self.emit(MInst::Cmp {
                    width: Width::B64,
                    lhs:   high,
                    rhs:   Operand::Imm(0),
                });
                // Its taken edge is filled in below.
                high_check = Some((self.current, low_half));
                self.emit(MInst::Jcc {
                    cond:      Cond::Ne,
                    taken:     low_half,
                    not_taken: low_half,
                });
                self.current = low_half;
                self.emit(MInst::Cmp {
                    width: Width::B64,
                    lhs:   low,
                    rhs:   last,
                });
                low
            },
        };
        let single = table
            .entries
            .iter()
            .all(|&entry| entry == table.entries[0])
            .then(|| table.targets[table.entries[0] as usize]);
        let jump = single.is_none().then(|| self.func.block(self.arena));
        let outside = self.func.block(self.arena);
        if let Some((block, low_half)) = high_check {
            *self.func.blocks[block.index()]
                .insts
                .last_mut()
                .expect("the block ends in the check of the high half") = MInst::Jcc {
                cond:      Cond::Ne,
                taken:     outside,
                not_taken: low_half,
            };
        }
        match (single, jump) {
            | (Some(target), _) => self.emit(MInst::Jcc {
                cond:      Cond::Be,
                taken:     target,
                not_taken: outside,
            }),
            | (None, Some(jump)) => {
                self.emit(MInst::Jcc {
                    cond:      Cond::A,
                    taken:     outside,
                    not_taken: jump,
                });
                self.current = jump;
                self.table_jump(index, table);
            },
            | (None, None) => unreachable!("a table that is not one block has a jump"),
        }
        self.current = outside;
    }

    /// `jmpq *` the entry of `table` at `index`: the table's address plus
    /// the entry, which is the block's distance from the table.
    fn table_jump(&mut self, index: Reg, table: JumpTable<'a>) {
        let number = u32::try_from(self.func.tables.len()).expect("jump tables fit u32");
        self.func.tables.push(table);
        let base = self.vreg();
        self.emit(MInst::Lea {
            dst:  base,
            addr: Mem::new(Base::JumpTable(number), 0),
        });
        let target = self.vreg();
        self.emit(MInst::Extend {
            signed: true,
            from:   Width::B32,
            to:     Width::B64,
            dst:    target,
            src:    Operand::Mem(Mem {
                base:  Base::Reg(base),
                index: Some(Index {
                    reg:   index,
                    scale: 4,
                }),
                disp:  0,
            }),
        });
        self.emit(MInst::Alu {
            op:    AluOp::Add,
            width: Width::B64,
            dst:   target,
            src:   Operand::Reg(base),
        });
        self.emit(MInst::JmpTable {
            target,
            table: number,
        });
    }

    /// `scrutinee - lowest` at the width of `ty`, zero-extended to 64
    /// bits. The extension is explicit even after a 32-bit subtraction,
    /// which the allocator's peephole may turn into a 64-bit `lea`.
    fn narrow_index(&mut self, scrutinee: Reg, ty: Type, lowest: u64) -> Reg {
        let mut index = scrutinee;
        if lowest != 0 {
            let width = op_width(ty);
            let src = self.half_operand(lowest, width);
            index = self.vreg();
            self.copy(index, scrutinee);
            self.emit(MInst::Alu {
                op: AluOp::Sub,
                width,
                dst: index,
                src,
            });
        }
        let from = width(ty);
        if from == Width::B64 {
            return index;
        }
        let extended = self.vreg();
        self.emit(MInst::Extend {
            signed: false,
            from,
            to: Width::B32,
            dst: extended,
            src: Operand::Reg(index),
        });
        extended
    }

    /// `scrutinee - lowest` of an `i128`, as its two halves.
    fn wide_index(&mut self, low: Reg, high: Reg, lowest: u128) -> (Reg, Reg) {
        if lowest == 0 {
            return (low, high);
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The halves are split here."
        )]
        let halves = [lowest as u64, (lowest >> 64) as u64];
        // Constants first: nothing may come between `sub` and `sbb`.
        let subtrahend = halves.map(|bits| {
            let reg = self.vreg();
            self.constant(reg, bits, Type::I64);
            reg
        });
        let index = (self.vreg(), self.vreg());
        self.copy(index.0, low);
        self.copy(index.1, high);
        for (op, dst, src) in [
            (AluOp::Sub, index.0, subtrahend[0]),
            (AluOp::Sbb, index.1, subtrahend[1]),
        ] {
            self.emit(MInst::Alu {
                op,
                width: Width::B64,
                dst,
                src: Operand::Reg(src),
            });
        }
        index
    }

    /// A compare of the scrutinee with `case` that goes to `taken` when
    /// they are equal; the current block becomes where it goes otherwise.
    fn case_compare(&mut self, scrutinee: Scrutinee, ty: Type, case: u128, taken: MBlock) {
        let next = self.func.block(self.arena);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The halves are split here; a narrower case has no high half."
        )]
        let (low_bits, high_bits) = (case as u64, (case >> 64) as u64);
        match scrutinee {
            | (low, None) => {
                let width = width(ty);
                let rhs = self.half_operand(low_bits, width);
                self.emit(MInst::Cmp {
                    width,
                    lhs: low,
                    rhs,
                });
            },
            | (low, Some(high)) => {
                let rhs = self.half_operand(low_bits, Width::B64);
                self.emit(MInst::Cmp {
                    width: Width::B64,
                    lhs: low,
                    rhs,
                });
                let high_half = self.func.block(self.arena);
                self.emit(MInst::Jcc {
                    cond:      Cond::Ne,
                    taken:     next,
                    not_taken: high_half,
                });
                self.current = high_half;
                let rhs = self.half_operand(high_bits, Width::B64);
                self.emit(MInst::Cmp {
                    width: Width::B64,
                    lhs: high,
                    rhs,
                });
            },
        }
        self.emit(MInst::Jcc {
            cond: Cond::E,
            taken,
            not_taken: next,
        });
        self.current = next;
    }

    /// `bits` as the source of an operation at `width`: an immediate, or a
    /// register it is loaded into when no immediate encodes it.
    fn half_operand(&mut self, bits: u64, width: Width) -> Operand {
        match immediate(bits, width) {
            | Some(imm) => Operand::Imm(imm),
            | None => {
                let reg = self.vreg();
                self.constant(reg, bits, Type::I64);
                Operand::Reg(reg)
            },
        }
    }
}

/// The index in `sorted` (ascending, distinct, each at most `modulus`) of
/// the case after the widest gap, where the gap before the first case is
/// the one round from the last.
pub(in crate::backend::native) fn start_after_widest_gap<T>(
    sorted: &[(u128, T)],
    modulus: u128,
) -> usize {
    let last = sorted[sorted.len() - 1].0;
    let mut widest = sorted[0].0.wrapping_sub(last) & modulus;
    let mut start = 0;
    for index in 1..sorted.len() {
        let gap = sorted[index].0 - sorted[index - 1].0;
        if gap > widest {
            widest = gap;
            start = index;
        }
    }
    start
}

/// The runs of cases at `offsets` (ascending and distinct) that get a jump
/// table, in order, as index ranges: from the first case on, the longest
/// run of at least [`MIN_TABLE_CASES`] cases that spans at most
/// [`MAX_ENTRIES_PER_CASE`] entries per case.
///
/// A run `i..=j` is dense when `offset[j] - offset[i] + 1` is at most
/// `MAX × (j - i + 1)`, that is, when `key[j] ≤ key[i] + MAX - 1` for
/// `key[k] = offset[k] - MAX × k`. The longest run from `i` therefore ends
/// at the last `j` whose key is that small, which a binary search over the
/// minimum of the keys from each index on finds, so the whole search takes
/// `n log n` steps for `n` cases however sparse they are.
pub(in crate::backend::native) fn dense_runs<'a>(
    offsets: &[u128],
    arena: &'a Bump,
) -> ArenaVec<'a, Range<usize>> {
    let mut runs = ArenaVec::new_in(arena);
    // No run spans a gap wider than a table of all the cases may be, and
    // between two such gaps the keys below cannot overflow.
    let widest = MAX_ENTRIES_PER_CASE.saturating_mul(offsets.len() as u128);
    let mut smallest = ArenaVec::with_capacity_in(offsets.len(), arena);
    let mut start = 0;
    while start < offsets.len() {
        let mut end = start + 1;
        while end < offsets.len() && offsets[end] - offsets[end - 1] <= widest {
            end += 1;
        }
        let count = end - start;
        // `key[k]`, plus `MAX × count` to stay positive.
        let key = |index: usize| {
            offsets[start + index] - offsets[start] + MAX_ENTRIES_PER_CASE * (count - index) as u128
        };
        // `smallest[k]`: the smallest key from `k` on.
        smallest.clear();
        smallest.extend((0..count).map(key));
        for index in (0..count.saturating_sub(1)).rev() {
            smallest[index] = smallest[index].min(smallest[index + 1]);
        }
        let mut first = 0;
        while first + MIN_TABLE_CASES <= count {
            let limit = key(first) + (MAX_ENTRIES_PER_CASE - 1);
            let shortest = first + MIN_TABLE_CASES - 1;
            let dense = smallest[shortest..].partition_point(|&key| key <= limit);
            if dense == 0 {
                first += 1;
            } else {
                let last = shortest + dense - 1;
                runs.push(start + first..start + last + 1);
                first = last + 1;
            }
        }
        start = end;
    }
    runs
}
