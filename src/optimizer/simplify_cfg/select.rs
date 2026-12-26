//! Bounded if-conversion of two-entry joins. Speculated operations lose
//! poison-producing flags; memory, division, calls and freeze never move.

use super::{
    Draft,
    Edge,
    OptimizationReport,
    Term,
};
use crate::ir::{
    Block,
    Entity,
    InstData,
    InstFlags,
    Opcode,
    Value,
};

/// Forms one select per differing argument of a diamond or triangle.
/// Partial bisect runs keep the branch and use each granted select on both
/// outgoing paths. Moving the arms is part of the first select rewrite.
///
/// Whether an arm or a join has other ways in is read from the count of
/// each block's incoming edges, which a conversion updates in place: the
/// branch becomes the join's only edge. Listing every block's predecessors
/// again after each conversion made a function of `n` diamonds cost `n`
/// squared. C99: §6.8.4.1 paragraph 2, pp. 133-134; PDF pp. 145-146.
pub(super) fn run(draft: &mut Draft<'_, '_>, report: &mut OptimizationReport) -> bool {
    let mut incoming = None;
    let mut changed = false;
    for index in 0..draft.blocks.len() {
        let block = Block::new(index);
        if !draft.block(block).alive {
            continue;
        }
        let Term::Brif {
            cond,
            then,
            otherwise,
        } = &draft.block(block).term
        else {
            continue;
        };
        let (cond, then, otherwise) = (draft.resolve(*cond), then.clone(), otherwise.clone());
        let candidate = |edge: &Edge<'_>| match &draft.block(edge.target).term {
            | Term::Jump(next)
                if edge.target != block
                    && edge.target != Draft::entry()
                    && !draft.is_labeled(edge.target)
                    && cheap_arm(draft, edge.target, block, cond) =>
                Some(next.target),
            | _ => None,
        };
        let join = if then.target == otherwise.target {
            Some(then.target)
        } else {
            candidate(&then)
                .filter(|&join| join == otherwise.target || candidate(&otherwise) == Some(join))
                .or_else(|| candidate(&otherwise).filter(|&join| join == then.target))
        };
        let Some(join) = join else {
            continue;
        };
        if join == block || join == Draft::entry() {
            continue;
        }
        let arms = [then.target, otherwise.target];
        // A direct edge is the triangle's empty arm. Other arms must be
        // single-entry blocks ending in a jump to this join.
        if [&then, &otherwise]
            .iter()
            .any(|edge| edge.target != join && candidate(edge) != Some(join))
        {
            continue;
        }
        let incoming = incoming.get_or_insert_with(|| draft.incoming_edge_counts());
        if arms
            .iter()
            .any(|&arm| arm != join && incoming[arm.index()] != 1)
        {
            continue;
        }
        // The branch's two edges reach the join, directly or through an
        // arm's jump; any other edge comes from another block.
        if incoming[join.index()] != 2 {
            continue;
        }
        let mut a = outgoing(draft, &then, join);
        let mut b = outgoing(draft, &otherwise, join);
        // Resolve arm parameters locally before comparing incoming values.
        for (out, edge) in [(&mut a, &then), (&mut b, &otherwise)] {
            if edge.target != join {
                for arg in &mut out.args {
                    let value = draft.resolve(*arg);
                    *arg = draft
                        .block(edge.target)
                        .params
                        .iter()
                        .position(|&p| p == value)
                        .map_or(value, |i| draft.resolve(edge.args[i]));
                }
            }
        }
        let mut moved = false;
        let mut complete = true;
        for i in 0..a.args.len() {
            let (x, y) = (draft.resolve(a.args[i]), draft.resolve(b.args[i]));
            if x == y {
                continue;
            }
            if !report.allow() {
                complete = false;
                break;
            }
            if !moved {
                for edge in [&then, &otherwise] {
                    if edge.target == join {
                        continue;
                    }
                    let params = draft.block(edge.target).params.clone();
                    for (&param, &arg) in params.iter().zip(&edge.args) {
                        draft.replace(param, arg);
                    }
                    while let Some(&inst) = draft.block(edge.target).insts.first() {
                        if matches!(draft.inst(inst), InstData::Binary { .. }) {
                            draft.set_flags(inst, InstFlags::empty());
                        }
                        draft.move_inst(inst, edge.target, block);
                    }
                }
                moved = true;
            }
            let ty = draft.value_type(x);
            let data = if matches!(
                draft.constant(x),
                Some(super::super::draft::Constant::Int(_, 1))
            ) && matches!(
                draft.constant(y),
                Some(super::super::draft::Constant::Int(_, 0))
            ) && ty.is_int()
                && ty != crate::ir::Type::I1
            {
                InstData::Unary {
                    opcode: Opcode::Zext,
                    ty,
                    arg: cond,
                }
            } else {
                InstData::Select {
                    ty,
                    args: [cond, x, y],
                }
            };
            let position = draft.block(block).insts.len();
            let value = draft
                .add_inst(block, position, data, Some(ty))
                .expect("select defines a value");
            a.args[i] = value;
            b.args[i] = value;
            changed = true;
        }
        if !moved {
            continue;
        }
        if complete {
            draft.block_mut(block).term = Term::Jump(a);
            for arm in arms {
                if arm != join {
                    draft.block_mut(arm).alive = false;
                    incoming[arm.index()] = 0;
                }
            }
            incoming[join.index()] = 1;
        } else {
            // Keep unconverted arguments path-dependent at the bisect limit.
            for (edge, outgoing) in [(&then, a), (&otherwise, b)] {
                if edge.target != join {
                    draft.block_mut(edge.target).term = Term::Jump(outgoing);
                } else if let Term::Brif {
                    then: t,
                    otherwise: f,
                    ..
                } = &mut draft.block_mut(block).term
                {
                    if then.target == join {
                        *t = outgoing;
                    } else {
                        *f = outgoing;
                    }
                }
            }
        }
    }
    changed
}

/// LLVM's two-entry phi folding budget is four cost units per arm.
fn cheap_arm(draft: &Draft<'_, '_>, block: Block, branch: Block, guard: Value) -> bool {
    cheap_arm_within(draft, block, 4, branch, guard)
}

/// Whether `block`'s instructions are safe to speculate at the end of
/// `branch`, before its branch on `guard` that leads to them, and cost at
/// most `budget` units. Constants and addresses cost zero; each permitted
/// computation costs one.
pub(super) fn cheap_arm_within(
    draft: &Draft<'_, '_>,
    block: Block,
    budget: u32,
    branch: Block,
    guard: Value,
) -> bool {
    let mut cost = 0;
    for &inst in &draft.block(block).insts {
        if draft.is_removed(inst) {
            continue;
        }
        if draft.inst_constant(inst).is_some() {
            continue;
        }
        let unit = match *draft.inst(inst) {
            | InstData::Binary {
                opcode:
                    Opcode::Iadd
                    | Opcode::Isub
                    | Opcode::Imul
                    | Opcode::And
                    | Opcode::Or
                    | Opcode::Xor
                    | Opcode::Shl
                    | Opcode::Lshr
                    | Opcode::Ashr
                    | Opcode::PtrAdd,
                ..
            }
            | InstData::IntCompare { .. }
            | InstData::Select { .. }
            | InstData::Unary {
                opcode:
                    Opcode::Zext
                    | Opcode::Sext
                    | Opcode::Trunc
                    | Opcode::Ptrtoint
                    | Opcode::Inttoptr
                    | Opcode::Bitcast,
                ..
            } => 1,
            // A floating comparison computes without trapping; what it can
            // do on the new path is raise the invalid exception for a NaN,
            // so it stays where it is in a module whose floating
            // environment is observable, and a signaling one wherever
            // traps are kept, unless the guard already raised it.
            | ref data @ InstData::FloatCompare { args, .. }
                if !draft.raises_where_moved(data)
                    || !draft.keeps_floating_environment(data)
                        && draft.signals_for(guard, branch, args) =>
                1,
            | InstData::Const { .. }
            | InstData::WideConst { .. }
            | InstData::Nullary {
                opcode: Opcode::Poison | Opcode::Null,
                ..
            }
            | InstData::StackAddr { .. }
            | InstData::GlobalAddr { .. }
            | InstData::FuncAddr { .. } => 0,
            | _ => return false,
        };
        cost += unit;
        if cost > budget {
            return false;
        }
    }
    true
}

fn outgoing<'s>(draft: &Draft<'_, 's>, edge: &Edge<'s>, join: Block) -> Edge<'s> {
    if edge.target == join {
        edge.clone()
    } else {
        let Term::Jump(next) = &draft.block(edge.target).term else {
            unreachable!()
        };
        next.clone()
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "This regression builds test IR with owned strings."
)]
mod tests {
    use super::*;
    use crate::{
        ir::{
            Profile,
            parse_module,
            verify_module,
        },
        optimizer::draft::analyzed_blocks,
        test_support::processor_time::{
            assert_linear_cost,
            cost,
        },
        util::bump::Bump,
    };
    /// A branch whose arm calls a function is no select: the pass must
    /// reject it before it builds any whole-function analysis, which it once
    /// did for every branch, so `n` such triangles cost `n` squared. The
    /// work is counted, not timed: the blocks the analyses cover
    /// (`draft::analysis::analyzed_blocks`) and the analysis bytes retained,
    /// both deterministic, where the processor time of the run had grown 8.5
    /// to 18.7 times from a quarter of the input while another suite loaded
    /// the machine, against a bound of 8 that a linear cost meets alone.
    #[test]
    fn ineligible_call_arms_use_bounded_analysis_and_scratch() {
        use std::fmt::Write as _;
        // The blocks analyzed and the analysis bytes retained for `count`
        // triangles.
        let triangles = |count: usize, calls: bool| {
            let mut text = "function @sink() external\nfunction @f(i1) external {\nblock0(v0: \
                            i1):\n"
                .to_owned();
            for index in 0..count {
                let arm = 2 * index + 1;
                let join = arm + 1;
                writeln!(
                    text,
                    " brif v0, block{arm}, block{join}\nblock{arm}:\n call @sink()\n jump \
                     block{join}\nblock{join}:"
                )
                .unwrap();
            }
            text.push_str(" return\n}\n");
            if !calls {
                text = text.replace(" call @sink()\n", "");
            }
            let arena = Bump::new();
            let module = parse_module(&arena, &text).unwrap();
            assert!(verify_module(&module, Profile::PreAbi, &Bump::new()).is_empty());
            let body = module
                .functions()
                .find(|(_, f)| f.name == "f")
                .unwrap()
                .1
                .body
                .as_ref()
                .unwrap();
            let scratch = Bump::new();
            let mut draft = Draft::lift(body, &scratch);
            let before = scratch.used();
            let mut report = OptimizationReport::new(None);
            let analyzed = analyzed_blocks();
            let changed = run(&mut draft, &mut report);
            (
                changed,
                analyzed_blocks() - analyzed,
                scratch.high_water() - before,
            )
        };
        for count in [1000, 10_000, 40_000] {
            let blocks = u64::try_from(2 * count + 2).unwrap();
            for calls in [true, false] {
                // No arm is a select's (an arm that calls never is, and an
                // empty one passes no value), so nothing changes; at most
                // one analysis of the function serves every branch.
                let (changed, analyzed, retained) = triangles(count, calls);
                assert!(!changed, "{count} triangles (calls={calls}) changed");
                assert!(
                    analyzed <= 2 * blocks,
                    "{count} triangles (calls={calls}) analyzed {analyzed} blocks of {blocks}"
                );
                assert!(
                    retained < count * 1024,
                    "{count} triangles (calls={calls}) retained {retained} analysis bytes"
                );
            }
        }
    }

    /// Each conversion updates the incoming-edge counts of the blocks it
    /// touches; listing every block's predecessors again after each one
    /// took 560 ms for the 6,383 blocks of a function that calls many x86
    /// intrinsics. Four times the diamonds may take eight times the
    /// processor time; the square would be sixteen.
    #[test]
    fn converting_many_diamonds_is_linear() {
        use std::fmt::Write as _;
        let time = |count: usize| {
            let mut text = "function @f(i1, i32, i32) -> i32 external {\nblock0(v0: i1, v1: i32, \
                            v2: i32):\n"
                .to_owned();
            for index in 0..count {
                let (then, join) = (3 * index + 1, 3 * index + 3);
                let last = if index == 0 { 1 } else { index + 2 };
                writeln!(
                    text,
                    " brif v0, block{then}, block{}\nblock{then}:\n jump \
                     block{join}(v{last})\nblock{}:\n jump block{join}(v2)\nblock{join}(v{}: i32):",
                    then + 1,
                    then + 1,
                    index + 3
                )
                .unwrap();
            }
            writeln!(text, " return v{}\n}}", count + 2).unwrap();
            let arena = Bump::new();
            let module = parse_module(&arena, &text).unwrap();
            assert!(verify_module(&module, Profile::PreAbi, &Bump::new()).is_empty());
            let body = module.functions().next().unwrap().1.body.as_ref().unwrap();
            let scratch = Bump::new();
            let mut draft = Draft::lift(body, &scratch);
            let mut report = OptimizationReport::new(None);
            let time = cost("converting diamonds", || {
                assert!(run(&mut draft, &mut report));
            });
            assert_eq!(report.transformations(), count as u64);
            time
        };
        assert_linear_cost("converting diamonds", 20_000, time);
    }
}
