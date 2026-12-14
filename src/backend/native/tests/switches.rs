//! Jump tables: which runs of cases get one, what the dispatch and the
//! table look like for each target (and that the direct encoders agree
//! with Clang's assembler on them, which [`assembly`] checks), and what
//! the allocator makes of the table's edges.

use std::process::Command;

use super::{
    assembly,
    assembly_with,
    function_text,
    spilled,
    with_allocation,
    with_selection,
};
use crate::{
    backend::{
        llvm::{
            OutputKind,
            Toolchain,
        },
        native::{
            isel::switch::{
                MAX_ENTRIES_PER_CASE,
                MIN_TABLE_CASES,
                dense_runs,
                start_after_widest_gap,
            },
            mir::{
                MBlock,
                MInst,
            },
            object::{
                encode,
                encode_coff,
            },
        },
    },
    ir::Entity,
    target::{
        CodeOptions,
        Target,
    },
    test_support::TempDir,
    util::bump::Bump,
};

/// An IR program of switches the C front end does not write: `i8`, `i16`
/// and `i128` scrutinees whose runs wrap, edges from one switch to one
/// block with different arguments, and a loop whose back edge is a table
/// entry that swaps two of its values. `end_to_end.rs` runs it against the
/// interpreter.
pub(super) const SWITCH_PROGRAM: &str = include_str!("switches.ir");

const TARGETS: [Target; 3] = [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc];

/// The runs of `cases` (ascending) as inclusive pairs of cases.
fn runs(cases: &[u128]) -> Vec<(u128, u128)> {
    let arena = Bump::new();
    dense_runs(cases, &arena)
        .iter()
        .map(|run| (cases[run.start], cases[run.end - 1]))
        .collect()
}

#[test]
fn a_run_needs_four_cases_and_a_tenth_of_its_table() {
    assert_eq!((MIN_TABLE_CASES, MAX_ENTRIES_PER_CASE), (4, 10));
    assert_eq!(runs(&[0, 1, 2]), []);
    assert_eq!(runs(&[0, 1, 2, 3]), [(0, 3)]);
    // 40 entries for four cases, and one more.
    assert_eq!(runs(&[0, 13, 26, 39]), [(0, 39)]);
    assert_eq!(runs(&[0, 13, 26, 40]), []);
    // The longest run from the first case, although a shorter one would
    // be denser.
    assert_eq!(
        runs(&[0, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110]),
        [(0, 110)]
    );
    assert_eq!(runs(&[0, 1000, 1001, 1002, 1003]), [(1000, 1003)]);
    // Two runs and the cases between and around them.
    assert_eq!(
        runs(&[
            5, 100, 101, 102, 104, 5000, 100_000, 100_001, 100_002, 100_010, 9_000_000
        ]),
        [(100, 104), (100_000, 100_010)]
    );
    // Gaps no table could span, up to the widest a type has.
    assert_eq!(
        runs(&[
            0,
            1,
            2,
            3,
            1 << 100,
            (1 << 100) + 1,
            (1 << 100) + 2,
            (1 << 100) + 9,
            u128::MAX
        ]),
        [(0, 3), (1 << 100, (1 << 100) + 9)]
    );
    assert_eq!(runs(&[0, u128::MAX - 2, u128::MAX - 1, u128::MAX]), []);
}

/// The search is `n log n`: these would take hours at `n²`.
#[test]
fn many_sparse_cases_are_searched_quickly() {
    let sparse: Vec<u128> = (0..200_000_u128).map(|case| case * 1000).collect();
    assert_eq!(runs(&sparse), []);
    let pairs: Vec<u128> = (0..200_000_u128)
        .map(|case| (case / 4) * 1000 + case % 4)
        .collect();
    assert_eq!(runs(&pairs).len(), 50_000);
    let dense: Vec<u128> = (0..200_000_u128).map(|case| case * 3).collect();
    assert_eq!(runs(&dense), [(0, 599_997)]);
}

/// A table is made in one pass over its cases however many blocks they
/// lead to: 100,000 cases with a block each, and as many whose edges each
/// need a block for an argument, cost about four times what 25,000 do.
/// Looking through the blocks already seen for each case, as this once
/// did, takes minutes here.
#[test]
fn a_table_of_many_distinct_blocks_is_made_quickly() {
    use std::fmt::Write as _;

    use crate::test_support::processor_time::{
        assert_linear_cost,
        cost,
    };
    for arguments in [false, true] {
        // A debug build takes about a second for 100,000 cases; the
        // quadratic search took more than a minute for 200,000 targets
        // alone.
        assert_linear_cost(
            format_args!("selecting a table (arguments: {arguments})"),
            100_000,
            |cases| {
                let mut ir = String::from(
                    "abi lowered\nfunction @f(i32) -> i32 external {\nblock0(v0: i32):\n    v1 = \
                     iconst.i32 7\n    switch v0, block1, [",
                );
                for case in 0..cases {
                    let separator = if case == 0 { "" } else { ", " };
                    let argument = if arguments { "(v1)" } else { "" };
                    write!(ir, "{separator}{case}: block{}{argument}", case + 2).unwrap();
                }
                ir.push_str("]\nblock1:\n    return v1\n");
                for case in 0..cases {
                    let (block, value) = (case + 2, case + 2);
                    if arguments {
                        writeln!(ir, "block{block}(v{value}: i32):\n    return v{value}").unwrap();
                    } else {
                        writeln!(ir, "block{block}:\n    return v0").unwrap();
                    }
                }
                ir.push_str("}\n");
                cost("selection", || {
                    with_selection(&ir, "f", Target::LinuxGnu, |_, func, _| {
                        let [table] = &func.tables[..] else {
                            panic!("one table, not {}", func.tables.len());
                        };
                        // The default's block, then each case's own.
                        assert_eq!(table.targets.len(), cases + 1);
                        assert!(
                            table
                                .entries
                                .iter()
                                .enumerate()
                                .all(|(case, &entry)| entry as usize == case + 1)
                        );
                        let mut distinct: Vec<_> =
                            table.targets.iter().map(|block| block.index()).collect();
                        distinct.sort_unstable();
                        distinct.dedup();
                        assert_eq!(distinct.len(), cases + 1);
                    });
                })
            },
        );
    }
}

#[test]
fn the_order_starts_after_the_widest_gap_of_the_cycle() {
    let start = |cases: &[u128], modulus| {
        let cases: Vec<_> = cases.iter().map(|&case| (case, ())).collect();
        start_after_widest_gap(&cases, modulus)
    };
    // Nothing wraps: the gap round from the last case is the widest.
    assert_eq!(start(&[10, 11, 12, 13], 0xFF), 0);
    // -3..=3 as bytes: the run starts at 253.
    assert_eq!(start(&[0, 1, 2, 3, 253, 254, 255], 0xFF), 4);
    // Both ends of a signed byte, split where unsigned order joins them.
    assert_eq!(start(&[126, 127, 128, 129], 0xFF), 0);
    // Every value of the type: no gap is wider than another.
    let all: Vec<u128> = (0..256).collect();
    assert_eq!(start(&all, 0xFF), 0);
    assert_eq!(start(&[0, 1, u128::MAX - 1, u128::MAX], u128::MAX), 2);
    assert_eq!(start(&[5], 0xFFFF), 0);
}

const DENSE: &str = "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    switch v0, block1, [10: block2, 11: block3, 12: block2, 14: block4, 16: block3, 900: block4]
block1:
    v1 = iconst.i32 0
    return v1
block2:
    v2 = iconst.i32 2
    return v2
block3:
    v3 = iconst.i32 3
    return v3
block4:
    v4 = iconst.i32 4
    return v4
}
";

#[test]
fn a_dense_run_jumps_through_a_table_and_the_rest_is_compared() {
    with_selection(DENSE, "f", Target::LinuxGnu, |_, func, _| {
        let [table] = &func.tables[..] else {
            panic!("one table, not {}", func.tables.len());
        };
        // 10 to 16, the gaps going where the default goes.
        assert_eq!(table.entries[..], [1, 2, 1, 0, 3, 0, 2]);
        assert_eq!(table.targets.len(), 4);
        let jump = func
            .blocks
            .iter()
            .position(|block| matches!(block.insts.last(), Some(MInst::JmpTable { .. })))
            .expect("a block ends in the table's jump");
        let mut successors: Vec<_> = func.successors(MBlock::new(jump)).collect();
        successors.sort_by_key(|block| block.index());
        let mut targets = table.targets.to_vec();
        targets.sort_by_key(|block| block.index());
        assert_eq!(successors, targets);
    });
    for target in TARGETS {
        let text = assembly(DENSE, target);
        let f = function_text(&text, "f");
        // The index is the scrutinee less the lowest case, as 32 unsigned
        // bits; 900 is compared on its own.
        let dispatch = [
            "\tcmpl\t$6, %e",
            "\tja\t.LBB0_",
            "\tleaq\t.LJTI0_0(%rip), %r",
            ",4), %r",
            "\tjmpq\t*%r",
            "\tcmpl\t$900, %e",
        ];
        let mut rest = f;
        for step in dispatch {
            let at = rest
                .find(step)
                .unwrap_or_else(|| panic!("{target:?}: no {step:?} in order in\n{f}"));
            rest = &rest[at + step.len()..];
        }
        assert!(f.contains("\tmovslq\t(%r"), "{f}");
        assert_eq!(f.matches("\tjmpq\t*").count(), 1, "{f}");
        let section = if target == Target::LinuxGnu {
            "\t.section\t.rodata\n"
        } else {
            "\t.section\t.rdata,\"dr\"\n"
        };
        let table = text
            .split_once(&format!("{section}\t.p2align\t2\n.LJTI0_0:\n"))
            .unwrap_or_else(|| panic!("{target:?}: no table in\n{text}"))
            .1;
        let entries: Vec<_> = table
            .lines()
            .take_while(|line| line.starts_with("\t.long\t"))
            .collect();
        assert_eq!(entries.len(), 7, "{table}");
        assert!(
            entries
                .iter()
                .all(|entry| entry.starts_with("\t.long\t.LBB0_") && entry.ends_with("-.LJTI0_0")),
            "{table}"
        );
        // 10 and 12 share a block, 13 and 15 the default's.
        assert_eq!(entries[0], entries[2]);
        assert_eq!(entries[3], entries[5]);
        assert_ne!(entries[0], entries[3]);
    }
}

#[test]
fn no_jump_tables_leaves_the_compare_chain() {
    for target in TARGETS {
        let code = CodeOptions {
            no_jump_tables: true,
            ..CodeOptions::default()
        };
        let text = assembly_with(DENSE, target, code);
        assert!(!text.contains(".LJTI"), "{text}");
        assert!(!text.contains("jmpq"), "{text}");
        for case in [10, 11, 12, 14, 16, 900] {
            assert!(text.contains(&format!("\tcmpl\t${case}, ")), "{text}");
        }
    }
}

#[test]
fn few_or_scattered_cases_are_compared() {
    for cases in [
        "1: block2, 2: block3, 3: block4",
        "1: block2, 20: block3, 40: block4, 60: block2, 80: block3",
    ] {
        let ir = DENSE.replace(
            "10: block2, 11: block3, 12: block2, 14: block4, 16: block3, 900: block4",
            cases,
        );
        let text = assembly(&ir, Target::LinuxGnu);
        assert!(!text.contains(".LJTI"), "{text}");
        assert!(!text.contains("jmpq"), "{text}");
    }
}

/// Cases that all lead to one block, with no gap, are one range check.
#[test]
fn a_run_to_one_block_is_a_range_check() {
    let ir = DENSE.replace(
        "10: block2, 11: block3, 12: block2, 14: block4, 16: block3, 900: block4",
        "-2: block2, -1: block2, 0: block2, 1: block2, 2: block2, 700: block3",
    );
    for target in TARGETS {
        let text = assembly(&ir, target);
        let f = function_text(&text, "f");
        assert!(!text.contains(".LJTI"), "{text}");
        assert!(!f.contains("jmpq"), "{f}");
        // `x + 2` below or equal 4, as unsigned.
        assert!(f.contains("\tcmpl\t$4, %e"), "{f}");
        assert!(f.contains("\tjbe\t") || f.contains("\tja\t"), "{f}");
        assert!(f.contains("\tcmpl\t$700, %e"), "{f}");
    }
}

/// A byte's cases -3 to 3 are one run from 253 round to 3, whose index is
/// the difference's low eight bits; a 16-bit run crosses 0x8000.
#[test]
fn narrow_runs_wrap_at_their_width() {
    let bytes = "abi lowered
function @f(i8) -> i32 external {
block0(v0: i8):
    switch v0, block1, [253: block2, 254: block3, 255: block2, 0: block3, 1: block2, 2: block3, 3: \
                 block2]
block1:
    v1 = iconst.i32 0
    return v1
block2:
    v2 = iconst.i32 2
    return v2
block3:
    v3 = iconst.i32 3
    return v3
}
";
    with_selection(bytes, "f", Target::LinuxGnu, |_, func, _| {
        let [table] = &func.tables[..] else {
            panic!("one table, not {}", func.tables.len());
        };
        assert_eq!(table.entries.len(), 7);
        // No gap: the default is in no entry.
        assert!(table.entries.iter().all(|&entry| entry != 0));
    });
    for target in TARGETS {
        let text = assembly(bytes, target);
        let f = function_text(&text, "f");
        assert!(f.contains("\tmovzbl\t%"), "{f}");
        assert!(f.contains("\tcmpl\t$6, %e"), "{f}");
        assert_eq!(f.matches("\tjmpq\t*").count(), 1, "{f}");
    }
    let shorts = bytes
        .replace("i8", "i16")
        .replace("253:", "32766:")
        .replace("254:", "32767:")
        .replace("255:", "32768:")
        .replace(" 0:", " 32769:")
        .replace(" 1:", " 32770:")
        .replace(" 2:", " 32771:")
        .replace(" 3:", " 32772:");
    for target in TARGETS {
        let text = assembly(&shorts, target);
        let f = function_text(&text, "f");
        assert!(f.contains("\tmovzwl\t%"), "{f}");
        assert!(f.contains("\tcmpl\t$6, %e"), "{f}");
        assert_eq!(f.matches("\tjmpq\t*").count(), 1, "{f}");
    }
}

/// A 64-bit run whose lowest case no immediate holds, and a 128-bit one
/// that crosses 2^64: the index is a 64- or 128-bit difference.
#[test]
fn wide_runs_subtract_their_lowest_case() {
    let long = "abi lowered
function @f(i64) -> i32 external {
block0(v0: i64):
    switch v0, block1, [9223372036854775806: block2, 9223372036854775807: block3, \
                9223372036854775808: block2, 9223372036854775809: block3, 9223372036854775811: \
                block2]
block1:
    v1 = iconst.i32 0
    return v1
block2:
    v2 = iconst.i32 2
    return v2
block3:
    v3 = iconst.i32 3
    return v3
}
";
    for target in TARGETS {
        let text = assembly(long, target);
        let f = function_text(&text, "f");
        assert!(f.contains("\tmovabsq\t$9223372036854775806, %r"), "{f}");
        assert!(f.contains("\tsubq\t%r"), "{f}");
        assert!(f.contains("\tcmpq\t$5, %r"), "{f}");
        assert_eq!(f.matches("\tjmpq\t*").count(), 1, "{f}");
    }
    let huge = "abi lowered
function @f(i64, i64) -> i32 external {
block0(v0: i64, v1: i64):
    v2 = zext.i128 v0
    v3 = zext.i128 v1
    v4 = iconst.i128 64
    v5 = shl.i128 v3, v4
    v6 = or.i128 v2, v5
    switch v6, block1, [18446744073709551614: block2, 18446744073709551615: block3, \
                18446744073709551616: block2, 18446744073709551617: block3, 18446744073709551620: \
                block2, 7: block3]
block1:
    v7 = iconst.i32 0
    return v7
block2:
    v8 = iconst.i32 2
    return v8
block3:
    v9 = iconst.i32 3
    return v9
}
";
    for target in TARGETS {
        let text = assembly(huge, target);
        let f = function_text(&text, "f");
        let sub = f.find("\tsubq\t%r").unwrap_or_else(|| panic!("{f}"));
        // The borrow goes straight into the high half.
        assert!(
            f[sub..].lines().nth(1).unwrap().starts_with("\tsbbq\t%r"),
            "{f}"
        );
        assert!(f.contains("\tcmpq\t$0, %r"), "{f}");
        assert!(f.contains("\tcmpq\t$6, %r"), "{f}");
        assert_eq!(f.matches("\tjmpq\t*").count(), 1, "{f}");
        assert_eq!(text.matches("-.LJTI0_0\n").count(), 7, "{text}");
    }
}

/// Edges with arguments get a block for their copies, which the table
/// names; edges to one block with other arguments get another.
#[test]
fn table_entries_name_the_blocks_of_their_edges_copies() {
    let ir = "abi lowered
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i32 100
    switch v0, block1(v1, v2), [1: block1(v2, v1), 2: block2, 3: block1(v2, v1), 4: block1(v1, \
              v1), 5: block2]
block1(v3: i32, v4: i32):
    v5 = isub.i32 v3, v4
    return v5
block2:
    return v1
}
";
    with_selection(ir, "f", Target::LinuxGnu, |_, func, _| {
        let [table] = &func.tables[..] else {
            panic!("one table, not {}", func.tables.len());
        };
        // The default's edge, (v2, v1) twice, block2 twice, and (v1, v1).
        assert_eq!(table.targets.len(), 4);
        assert_eq!(table.entries[..], [1, 2, 1, 3, 2]);
    });
    for target in TARGETS {
        let text = assembly(ir, target);
        assert_eq!(text.matches("\tjmpq\t*").count(), 1, "{text}");
    }
}

/// A table in a loop: its edges are split where a value must move, the
/// checker accepts the allocation (it runs on every one in a debug
/// build), and with every value spilled the table's address and the jump's
/// target go through the scratch registers.
#[test]
fn the_allocator_places_moves_on_a_tables_edges() {
    let ir = "abi lowered
function @f(i64) -> i64 external {
block0(v0: i64):
    v1 = iconst.i64 0
    v2 = iconst.i64 1
    jump block1(v0, v1, v2)
block1(v3: i64, v4: i64, v5: i64):
    v6 = iconst.i64 7
    v7 = urem.i64 v3, v6
    v8 = iconst.i64 3
    v9 = udiv.i64 v3, v8
    switch v7, block8(v4), [0: block2, 1: block3, 2: block2, 3: block4(v5), 4: block1(v9, v5, v4), \
              5: block5, 6: block3]
block2:
    v10 = iadd.i64 v4, v5
    jump block6(v10)
block3:
    v11 = xor.i64 v4, v3
    jump block6(v11)
block4(v12: i64):
    v13 = imul.i64 v12, v6
    jump block6(v13)
block5:
    v14 = isub.i64 v4, v3
    jump block6(v14)
block6(v15: i64):
    v16 = iconst.i64 0
    v17 = icmp.i64 eq v3, v16
    brif v17, block8(v15), block7
block7:
    v18 = iconst.i64 1
    v19 = isub.i64 v3, v18
    v20 = iadd.i64 v5, v18
    jump block1(v19, v15, v20)
block8(v21: i64):
    return v21
}
";
    for target in TARGETS {
        with_allocation(ir, "f", target, |_, func, _| {
            assert_eq!(func.tables.len(), 1);
            let table = &func.tables[0];
            // Each target is a block of the function, reached from the
            // jump's block.
            let jump = func
                .blocks
                .iter()
                .position(|block| matches!(block.insts.last(), Some(MInst::JmpTable { .. })))
                .expect("a block ends in the table's jump");
            assert!(
                table
                    .targets
                    .iter()
                    .all(|target| target.index() < func.blocks.len() && target.index() != jump)
            );
        });
        let text = assembly(ir, target);
        assert_eq!(text.matches("\tjmpq\t*").count(), 1, "{text}");
        let text = spilled(ir, target);
        assert!(text.contains("\tleaq\t.LJTI0_0(%rip), %r1"), "{text}");
        assert!(text.contains("\tjmpq\t*%r1"), "{text}");
    }
}

/// A branch on a constant leaves its other side unselected, and the
/// allocator drops the blocks nothing reaches any more: a `switch` there
/// leaves no table behind, and the function's other table keeps its name.
#[test]
fn a_switch_no_path_reaches_leaves_no_table() {
    let ir = "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i1 1
    brif v1, block6, block5
block5:
    switch v0, block1, [10: block2, 11: block3, 12: block2, 14: block4, 16: block3]
block6:
    switch v0, block1, [1: block2, 2: block3, 3: block4, 4: block2]
block1:
    v2 = iconst.i32 0
    return v2
block2:
    v3 = iconst.i32 2
    return v3
block3:
    v4 = iconst.i32 3
    return v4
block4:
    v5 = iconst.i32 4
    return v5
}
";
    for target in TARGETS {
        let text = assembly(ir, target);
        assert_eq!(text.matches("\tjmpq\t*").count(), 1, "{text}");
        assert_eq!(text.matches(":\n\t.long\t.LBB0_").count(), 1, "{text}");
        assert_eq!(text.matches("-.LJTI0_").count(), 4, "{text}");
        let table = text
            .lines()
            .find(|line| line.starts_with(".LJTI0_"))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(
            text.contains(&format!("\tleaq\t{}(%rip), ", table.trim_end_matches(':'))),
            "{text}"
        );
    }
}

/// A table refers to its function's code, so it is discarded with a
/// COMDAT function: in the function's group on ELF, after the code in the
/// function's own section on COFF.
#[test]
fn a_comdat_functions_table_is_discarded_with_it() {
    let ir = DENSE.replace("-> i32 external {", "-> i32 linkonce {");
    let text = assembly(&ir, Target::LinuxGnu);
    assert!(
        text.contains("\t.section\t.rodata.f,\"aG\",@progbits,f,comdat\n\t.p2align\t2\n.LJTI0_0:"),
        "{text}"
    );
    for target in [Target::WindowsGnu, Target::WindowsMsvc] {
        let text = assembly(&ir, target);
        assert!(
            text.contains("\t.seh_endproc\n\t.p2align\t2\n.LJTI0_0:"),
            "{target:?}:\n{text}"
        );
        assert!(!text.contains(".rdata"), "{target:?}:\n{text}");
    }
}

/// A COMDAT function with a table and floating-point constants (C's
/// `inline double f(int, double)` for the MSVC target), which two objects
/// define, and `caller`, which calls it.
fn shared_function(caller: &str) -> String {
    format!(
        "abi lowered
function @f(i32, f64) -> f64 linkonce {{
block0(v0: i32, v1: f64):
    switch v0, block1, [0: block2, 1: block3, 2: block4, 3: block5]
block1:
    v2 = fconst.f64 0x0000000000000000
    return v2
block2:
    v3 = fneg.f64 v1
    return v3
block3:
    return v1
block4:
    v4 = fconst.f64 0x3FF0000000000000
    v5 = fadd.f64 v1, v4
    return v5
block5:
    v6 = fconst.f64 0x3FF0000000000000
    v7 = fsub.f64 v1, v6
    return v7
}}

function @{caller}(i32, f64) -> f64 external {{
block0(v0: i32, v1: f64):
    v2 = call @f(v0, v1)
    return v2
}}
"
    )
}

/// The constants of a COMDAT function are in a section every object
/// keeps, and its table is not: on COFF the table comes before the
/// constants leave the function's section, on ELF it names the function's
/// group.
#[test]
fn a_comdat_functions_table_stays_out_of_the_constants_section() {
    let ir = shared_function("entry");
    let text = assembly(&ir, Target::LinuxGnu);
    assert!(
        text.contains(
            "\t.section\t.rodata.f,\"aG\",@progbits,f,comdat\n\t.p2align\t2\n.LJTI0_0:\n\t.long\t"
        ),
        "{text}"
    );
    for target in [Target::WindowsGnu, Target::WindowsMsvc] {
        let text = assembly(&ir, target);
        let table = text
            .find("\t.seh_endproc\n\t.p2align\t2\n.LJTI0_0:\n\t.long\t")
            .unwrap_or_else(|| panic!("{target:?}:\n{text}"));
        let constants = text
            .find("\t.section\t.rdata,\"dr\"\n\t.p2align\t4\n.L")
            .unwrap_or_else(|| panic!("{target:?}:\n{text}"));
        assert!(table < constants, "{target:?}:\n{text}");
        // Nothing follows the constants but the caller.
        assert_eq!(text.matches(".LJTI").count(), 6, "{target:?}:\n{text}");
        assert_eq!(text.matches(".rdata").count(), 1, "{target:?}:\n{text}");
    }
}

/// Two objects that define one COMDAT function with a table link: the
/// linker keeps the first definition and discards the second with its
/// table. A table left in the second object's `.rdata` (where the
/// function's constants are) stopped `lld-link` with "relocation against
/// symbol in discarded section". Linked from the direct objects and from
/// the listings Clang assembles, for each target, with unreferenced
/// sections collected on ELF.
#[test]
fn objects_sharing_a_comdat_function_with_a_table_link() {
    for target in TARGETS {
        let toolchain = Toolchain::bundled(match target {
            | Target::LinuxGnu => Target::LinuxGnu,
            // The MSVC selector avoids MinGW discovery on a Linux host.
            | _ => Target::WindowsMsvc,
        })
        .unwrap();
        let Some(linker) = linker(&toolchain, target) else {
            eprintln!("skipping {target:?}: the bundled toolchain has no linker for it");
            continue;
        };
        let directory = TempDir::new("jump-table-comdat");
        for assembled in [false, true] {
            let mut link = Command::new(linker.get_program());
            _ = link.args(linker.get_args());
            let image = directory.join(format!("linked-{assembled}"));
            _ = match target {
                | Target::WindowsMsvc => link.arg(format!("/out:{}", image.display())),
                | _ => link.arg("-o").arg(&image),
            };
            for caller in ["other", "entry"] {
                let text = assembly(&shared_function(caller), target);
                let object = directory.join(format!("{caller}-{assembled}.o"));
                if assembled {
                    let listing = directory.join(format!("{caller}.s"));
                    std::fs::write(&listing, &text).unwrap();
                    toolchain
                        .assemble(&listing, &object, target, OutputKind::Object)
                        .unwrap();
                } else {
                    let arena = Bump::new();
                    let bytes = if target == Target::LinuxGnu {
                        encode(&text, &arena)
                    } else {
                        encode_coff(&text, target, &arena)
                    };
                    std::fs::write(&object, bytes.unwrap()).unwrap();
                }
                _ = link.arg(&object);
            }
            let outcome = link.output().unwrap();
            assert!(
                outcome.status.success(),
                "{target:?} (assembled: {assembled}): {}",
                String::from_utf8_lossy(&outcome.stderr)
            );
            assert!(image.is_file(), "{target:?}");
        }
    }
}

/// The bundled LLD for `target` with the options of a freestanding link
/// whose entry is `entry`, if the toolchain has one: `ld.lld` for ELF and
/// MinGW, and `lld-link` for MSVC, which is `lld -flavor link` where only
/// the generic driver is installed.
fn linker(toolchain: &Toolchain, target: Target) -> Option<Command> {
    let tool = |name: &str| {
        let path = toolchain
            .clang()
            .with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        path.is_file().then(|| Command::new(path))
    };
    match target {
        | Target::WindowsMsvc => {
            let mut command = tool("lld-link").or_else(|| {
                let mut generic = tool("lld")?;
                _ = generic.args(["-flavor", "link"]);
                Some(generic)
            })?;
            _ = command.args(["/entry:entry", "/subsystem:console", "/nodefaultlib"]);
            Some(command)
        },
        | Target::WindowsGnu => {
            let mut command = tool("ld.lld")?;
            _ = command.args([
                "-m",
                "i386pep",
                "--entry",
                "entry",
                "--subsystem",
                "console",
            ]);
            Some(command)
        },
        | _ => {
            let mut command = tool("ld.lld")?;
            _ = command.args(["--entry", "entry", "--gc-sections"]);
            Some(command)
        },
    }
}

/// With `-fpic` the table is what it is without: distances, not
/// addresses, so nothing in it is relocated when the library is loaded.
#[test]
fn position_independent_code_has_the_same_table() {
    let plain = assembly(DENSE, Target::LinuxGnu);
    let code = CodeOptions {
        relocation: crate::target::Relocation::parse("-fPIC"),
        ..CodeOptions::default()
    };
    let pic = assembly_with(DENSE, Target::LinuxGnu, code);
    let table = |text: &str| text[text.find(".LJTI0_0:").unwrap()..].to_owned();
    assert_eq!(table(&plain), table(&pic));
    assert!(!table(&pic).contains(".quad"), "{pic}");
}
