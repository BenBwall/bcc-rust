//! Control-flow edges, reverse post-order and dominator trees.

use std::fmt::Write as _;

use super::*;
use crate::test_support::processor_time::{
    assert_linear_cost,
    cost,
};

/// The edges and dominator tree of the only function in `text`, checked by
/// `check` with block numbers.
fn with_tree(text: &str, check: impl FnOnce(&Body<'_>, &ControlFlowGraph<'_>, &DominatorTree<'_>)) {
    let arena = Bump::new();
    let module = parse(&arena, text);
    let (_, function) = module.functions().next().unwrap();
    let body = function.body.as_ref().unwrap();
    let scratch = Bump::new();
    let cfg = ControlFlowGraph::compute(body, &scratch);
    let tree = DominatorTree::compute(body, &cfg, &scratch);
    check(body, &cfg, &tree);
}

fn blocks(numbers: &[usize]) -> Vec<Block> {
    numbers.iter().map(|&number| Block::new(number)).collect()
}

fn idoms(body: &Body<'_>, tree: &DominatorTree<'_>) -> Vec<Option<u32>> {
    body.blocks()
        .map(|block| tree.idom(block).map(Block::as_u32))
        .collect()
}

#[test]
fn diamond() {
    with_tree(
        "\
function @f(i1) external {
block0(v0: i1):
    brif v0, block1, block2
block1:
    jump block3
block2:
    jump block3
block3:
    return
}
",
        |body, cfg, tree| {
            assert_eq!(cfg.block_count(), 4);
            assert_eq!(cfg.successors(Block::new(0)), blocks(&[1, 2]));
            assert_eq!(cfg.predecessors(Block::new(3)), blocks(&[1, 2]));
            assert_eq!(cfg.predecessors(Block::new(0)), []);
            assert_eq!(tree.reverse_post_order(), blocks(&[0, 2, 1, 3]));
            assert_eq!(idoms(body, tree), [None, Some(0), Some(0), Some(0)]);
            assert!(tree.dominates(Block::new(0), Block::new(3)));
            assert!(tree.dominates(Block::new(3), Block::new(3)));
            assert!(!tree.dominates(Block::new(1), Block::new(3)));
            assert!(!tree.dominates(Block::new(3), Block::new(0)));
        },
    );
}

#[test]
fn loop_with_exit() {
    with_tree(
        "\
function @f(i1) external {
block0(v0: i1):
    jump block1
block1:
    brif v0, block2, block3
block2:
    jump block1
block3:
    return
}
",
        |body, cfg, tree| {
            assert_eq!(cfg.predecessors(Block::new(1)), blocks(&[0, 2]));
            assert_eq!(idoms(body, tree), [None, Some(0), Some(1), Some(1)]);
            assert!(tree.dominates(Block::new(1), Block::new(2)));
            assert!(!tree.dominates(Block::new(2), Block::new(1)));
        },
    );
}

#[test]
fn irreducible_loop_is_dominated_by_its_entry_split() {
    // Block 1 and block 2 form a loop entered at both blocks, so neither
    // dominates the other.
    with_tree(
        "\
function @f(i1) external {
block0(v0: i1):
    brif v0, block1, block2
block1:
    brif v0, block2, block3
block2:
    jump block1
block3:
    return
}
",
        |body, _, tree| {
            assert_eq!(idoms(body, tree), [None, Some(0), Some(0), Some(1)]);
            assert!(!tree.dominates(Block::new(1), Block::new(2)));
            assert!(!tree.dominates(Block::new(2), Block::new(1)));
        },
    );
}

#[test]
fn unreachable_blocks_are_outside_the_tree() {
    with_tree(
        "\
function @f() external {
block0:
    return
block1:
    jump block2
block2:
    switch v0, block1, [1: block2, 2: block1]
block3:
    v0 = iconst.i32 0
    jump block2
}
",
        |body, cfg, tree| {
            assert_eq!(
                cfg.successors(Block::new(2)),
                blocks(&[1, 2]),
                "repeated targets are listed once"
            );
            assert_eq!(tree.reverse_post_order(), blocks(&[0]));
            assert_eq!(idoms(body, tree), [None; 4]);
            assert!(!tree.is_reachable(Block::new(3)));
            assert!(!tree.dominates(Block::new(3), Block::new(2)));
        },
    );
}

#[test]
fn large_switch_preserves_order_and_builds_edges_quickly() {
    // Four times the targets cost about four times as much; successor
    // deduplication that compared each target with those before it would
    // cost sixteen.
    assert_linear_cost("four CFG constructions", 20_000, |targets| {
        let mut text = format!(
            "function @f(i32) external {{\nblock0(v0: i32):\n    switch v0, block{targets}, ["
        );
        for (case, target) in (1..=targets).rev().enumerate() {
            if case != 0 {
                text.push_str(", ");
            }
            // Each target appears twice, as well as the default's repetition.
            write!(
                text,
                "{}: block{target}, {}: block{target}",
                case * 2,
                case * 2 + 1
            )
            .unwrap();
        }
        text.push_str("]\n");
        for target in 1..=targets {
            writeln!(text, "block{target}:").unwrap();
            text.push_str(if target == 2 {
                "    jump block1\n"
            } else {
                "    return\n"
            });
        }
        text.push_str("}\n");
        let arena = Bump::new();
        let module = parse(&arena, &text);
        let body = module.functions().next().unwrap().1.body.as_ref().unwrap();
        cost("four CFG constructions", || {
            for _ in 0..4 {
                let scratch = Bump::new();
                let cfg = ControlFlowGraph::compute(body, &scratch);
                assert_eq!(cfg.successors(Block::new(0)).len(), targets);
                for (index, &block) in cfg.successors(Block::new(0)).iter().enumerate() {
                    assert_eq!(block, Block::new(targets - index));
                }
                assert_eq!(cfg.predecessors(Block::new(0)), []);
                assert_eq!(cfg.predecessors(Block::new(1)), blocks(&[0, 2]));
                for target in 2..=targets {
                    assert_eq!(cfg.predecessors(Block::new(target)), blocks(&[0]));
                }
            }
        })
    });
}

#[test]
fn deep_chains_need_no_native_recursion() {
    let mut text = String::from("function @f() external {\nblock0:\n    jump block1\n");
    let depth = 50_000;
    for block in 1..depth {
        writeln!(text, "block{block}:\n    jump block{}", block + 1).unwrap();
    }
    writeln!(text, "block{depth}:\n    return\n}}").unwrap();
    with_tree(&text, |body, _, tree| {
        assert_eq!(tree.reverse_post_order().len(), body.block_count());
        assert!(tree.dominates(Block::new(1), Block::new(depth)));
        assert_eq!(tree.idom(Block::new(depth)), Some(Block::new(depth - 1)));
    });
}

/// Whether `a` is `b` or one of its dominators, by walking up the tree.
fn dominates_by_walk(tree: &DominatorTree<'_>, a: Block, mut b: Block) -> bool {
    if !tree.is_reachable(a) || !tree.is_reachable(b) {
        return false;
    }
    loop {
        if a == b {
            return true;
        }
        match tree.idom(b) {
            | Some(parent) => b = parent,
            | None => return false,
        }
    }
}

#[test]
fn interval_dominance_agrees_with_the_tree_walk() {
    // Nested loops, a diamond, a shared exit and an unreachable block.
    with_tree(
        "\
function @f(i1) external {
block0(v0: i1):
    brif v0, block1, block6
block1:
    brif v0, block2, block3
block2:
    jump block4
block3:
    jump block4
block4:
    brif v0, block1, block5
block5:
    brif v0, block4, block6
block6:
    return
block7:
    jump block4
}
",
        |body, _, tree| {
            for a in body.blocks() {
                for b in body.blocks() {
                    assert_eq!(
                        tree.dominates(a, b),
                        dominates_by_walk(tree, a, b),
                        "{a} dominates {b}"
                    );
                }
            }
        },
    );
}

#[test]
fn dominance_queries_on_deep_trees_take_constant_time() {
    // A chain of diamonds, as a long sequence of `if` statements lowers to:
    // every query below would otherwise walk the whole tree, so four times
    // the diamonds would cost sixteen times as much.
    assert_linear_cost("dominance queries", 20_000, |diamonds| {
        let mut text = String::from("function @f(i1) external {\nblock0(v0: i1):\n");
        for diamond in 0..diamonds {
            let head = diamond * 3;
            writeln!(
                text,
                "    brif v0, block{}, block{}\nblock{}:\n    jump block{}\nblock{}:\n    jump \
                 block{}\nblock{}:",
                head + 1,
                head + 2,
                head + 1,
                head + 3,
                head + 2,
                head + 3,
                head + 3
            )
            .unwrap();
        }
        text.push_str("    return\n}\n");
        let mut time = None;
        with_tree(&text, |_, _, tree| {
            let last = Block::new(diamonds * 3);
            // Ten rounds, so that a quarter of the diamonds takes tens of
            // milliseconds.
            time = Some(cost("dominance queries", || {
                for _ in 0..10 {
                    for diamond in 0..diamonds {
                        let head = Block::new(diamond * 3);
                        assert!(tree.dominates(head, last));
                        assert!(!tree.dominates(last, head));
                        assert!(!tree.dominates(Block::new(diamond * 3 + 1), last));
                    }
                }
            }));
        });
        time.unwrap()
    });
}
