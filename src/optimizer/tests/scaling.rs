//! Compile time on large functions: each pass must cost about the size of
//! the function, not its square.
//!
//! Every test builds one stress shape as IR text at a size and at a quarter
//! of it, and compares the processor time of the pass under test on the two
//! ([`assert_linear_cost`]): four times the shape may cost four times as
//! much, at most eight, where a square would cost sixteen; waiting for a
//! loaded machine inflates neither. The shapes are those of C programs on
//! which a pass that worked once per slot, loop, parameter or edge over the
//! whole function took seconds in an unoptimized build: 44 s in `sroa` for
//! 4,000 small aggregates, 10 s in `sroa` and in `gvn` for a pointer stepped
//! 8,000 times, 5 s in `promote` for 4,000 slots across as many branches,
//! 5 s in `licm` for 2,000 loops, 2 s in `sccp` for a join of 4,000
//! parameters and in `known-bits` for a `switch` of 8,000 cases, where each
//! pass takes some tens of milliseconds now: the quadratic work dominates
//! at a quarter of each size too. The shapes added later are sized the same
//! way. The index of written bytes in `gvn` cost a large factor rather than
//! a square (2.3 s for 480,000 stores of 16 bytes, and 0.35 s without it),
//! so its test compares with the same pass on the same stores without a
//! load instead.

use std::fmt::Write as _;

use super::*;
use crate::test_support::processor_time::{
    ProcessorTime,
    assert_cost_ratio,
    assert_linear_cost,
    cost,
    processor_time,
};

/// Runs `passes` once each over `shape` at `size` and at a quarter of it,
/// and checks that `timed` made at least `rewrites` of the size rewrites
/// each time, in at most [`QUADRUPLE_BOUND`] times the processor time at
/// the quarter.
///
/// [`QUADRUPLE_BOUND`]: crate::test_support::processor_time::QUADRUPLE_BOUND
fn assert_scales(
    shape: impl Fn(usize) -> String,
    size: usize,
    passes: &[Pass],
    timed: Pass,
    rewrites: impl Fn(usize) -> u64,
) {
    assert_linear_cost(timed, size, |size| {
        pass_time(&shape(size), passes, timed, rewrites(size))
    });
}

/// Runs `passes` once each over `text` and checks that `timed` made at least
/// `rewrites` rewrites, in less than `bound` times the processor time
/// `reference` measures.
fn assert_scales_against(
    text: &str,
    passes: &[Pass],
    timed: Pass,
    rewrites: u64,
    bound: f64,
    reference: impl FnMut() -> ProcessorTime,
) {
    assert_cost_ratio(timed, bound, reference, || {
        pass_time(text, passes, timed, rewrites)
    });
}

/// Runs the passes before `timed` in `passes` over `text`, and then `timed`,
/// which must make at least `rewrites` rewrites; the processor time it took.
fn pass_time(text: &str, passes: &[Pass], timed: Pass, rewrites: u64) -> ProcessorTime {
    let before = &passes[..passes
        .iter()
        .position(|&pass| pass == timed)
        .expect("the timed pass is one of the passes")];
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, text);
    if !before.is_empty() {
        _ = optimize(
            &mut module,
            &OptimizerOptions {
                verify_each: false,
                ..only(before)
            },
            &scratch,
        );
    }
    let options = OptimizerOptions {
        verify_each: false,
        ..only(&[timed])
    };
    let (report, time) = processor_time(timed, || optimize(&mut module, &options, &scratch));
    assert_verifies(&module, "the optimized stress function");
    let stats = report.stats(timed);
    assert!(
        stats.changes >= rewrites,
        "{timed} made {} rewrites of {rewrites}",
        stats.changes
    );
    time
}

/// IR text under construction, with the next free value number.
struct Text {
    out:  String,
    next: usize,
}

impl Text {
    fn new(header: &str) -> Self {
        Self {
            out:  header.to_owned(),
            next: 0,
        }
    }

    /// Takes `count` value numbers and returns the first.
    fn values(&mut self, count: usize) -> usize {
        self.next += count;
        self.next - count
    }

    fn line(&mut self, line: fmt::Arguments<'_>) {
        writeln!(self.out, "{line}").unwrap();
    }
}

/// `count` two-field aggregates, each stored and loaded by field: one
/// component per aggregate for `sroa`, and two slots each for `promote`.
fn aggregates(count: usize) -> String {
    let mut text = Text::new("function @f(i32) -> i32 external {\n");
    for slot in 0..count {
        text.line(format_args!("    slot{slot} = stack_slot 8, align 4"));
    }
    text.line(format_args!("block0(v0: i32):\n    v1 = iconst.i64 4"));
    text.next = 2;
    let mut sum = 0;
    for slot in 0..count {
        let v = text.values(6);
        text.line(format_args!(
            "    v{v} = stack_addr slot{slot}\n    store.i32 v0, v{v}, align 4\n    v{b} = \
             ptr_add inbounds v{v}, v1\n    store.i32 v{sum}, v{b}, align 4\n    v{x} = load.i32 \
             v{v}, align 4\n    v{y} = load.i32 v{b}, align 4\n    v{s} = xor.i32 v{x}, v{y}\n    \
             v{t} = iadd.i32 v{sum}, v{s}",
            b = v + 1,
            x = v + 2,
            y = v + 3,
            s = v + 4,
            t = v + 5,
        ));
        sum = v + 5;
    }
    text.line(format_args!("    return v{sum}\n}}"));
    text.out
}

#[test]
fn sroa_splits_many_aggregates_in_linear_time() {
    const COUNT: usize = 4000;
    assert_scales(
        aggregates,
        COUNT,
        &[Pass::Sroa, Pass::Promote],
        Pass::Sroa,
        |count| count as u64,
    );
}

/// `count` slots where each is a whole copy of the one before, the first
/// filled from other memory and the last copied out: one component whose
/// fields and whose reach of other memory pass from copy to copy.
fn copy_chain(count: usize) -> String {
    let mut text = Text::new("function @f(ptr, ptr) -> i32 external {\n");
    for slot in 0..count {
        text.line(format_args!("    slot{slot} = stack_slot 16, align 4"));
    }
    text.line(format_args!(
        "block0(v0: ptr, v1: ptr):\n    v2 = iconst.i64 16\n    v3 = stack_addr slot0\n    copy \
         v3, v0, v2, align 4"
    ));
    text.next = 4;
    for slot in 1..count {
        let v = text.values(1);
        text.line(format_args!(
            "    v{v} = stack_addr slot{slot}\n    copy v{v}, v{}, v2, align 4",
            v - 1
        ));
    }
    let last = text.next - 1;
    let load = text.values(1);
    text.line(format_args!(
        "    copy v1, v{last}, v2, align 4\n    v{load} = load.i32 v{last}, align 4\n    return \
         v{load}\n}}"
    ));
    text.out
}

#[test]
fn sroa_follows_a_chain_of_copies_in_linear_time() {
    assert_scales(copy_chain, 16_000, &[Pass::Sroa], Pass::Sroa, |_| 1);
}

/// One pointer stepped through a buffer `count` times, with a store at each
/// step: every address is `count` `ptr_add`s from the slot at worst.
fn pointer_steps(count: usize) -> String {
    let mut text = Text::new("function @sink(ptr) external\nfunction @f() -> i32 external {\n");
    text.line(format_args!(
        "    slot0 = stack_slot {}, align 1\nblock0:\n    v0 = stack_addr slot0\n    v1 = \
         iconst.i64 1\n    v2 = iconst.i8 7",
        count + 8
    ));
    text.next = 3;
    let mut pointer = 0;
    for _ in 0..count {
        let v = text.values(1);
        text.line(format_args!(
            "    v{v} = ptr_add inbounds v{pointer}, v1\n    store.i8 v2, v{v}, align 1"
        ));
        pointer = v;
    }
    let v = text.values(2);
    text.line(format_args!(
        "    call @sink(v0)\n    v{v} = load.i8 v{pointer}, align 1\n    v{} = sext.i32 v{v}\n    \
         return v{}\n}}",
        v + 1,
        v + 1
    ));
    text.out
}

#[test]
fn a_long_chain_of_pointer_steps_is_followed_once() {
    assert_scales(pointer_steps, 32_000, &[Pass::Sroa], Pass::Sroa, |_| 0);
    assert_scales(pointer_steps, 32_000, &[Pass::Gvn], Pass::Gvn, |_| 0);
}

/// `count` scalar slots, each stored, conditionally stored again and loaded
/// after the join: a function with as many slots as blocks, each slot used
/// in three of them.
fn slots_across_diamonds(count: usize) -> String {
    let mut text = Text::new("function @sink(i32) external\nfunction @f(i32, i1) external {\n");
    for slot in 0..count {
        text.line(format_args!("    slot{slot} = stack_slot 4, align 4"));
    }
    text.line(format_args!("block0(v0: i32, v1: i1):"));
    text.next = 2;
    for slot in 0..count {
        let v = text.values(2);
        text.line(format_args!(
            "    v{v} = stack_addr slot{slot}\n    store.i32 v0, v{v}, align 4\n    brif v1, \
             block{arm}, block{join}\nblock{arm}:\n    store.i32 v{previous}, v{v}, align 4\n    \
             jump block{join}\nblock{join}:\n    v{x} = load.i32 v{v}, align 4\n    call \
             @sink(v{x})",
            arm = 2 * slot + 1,
            join = 2 * slot + 2,
            x = v + 1,
            previous = if slot == 0 { 0 } else { v - 1 },
        ));
    }
    text.line(format_args!("    return\n}}"));
    text.out
}

#[test]
fn promote_visits_only_the_blocks_of_each_slot() {
    const COUNT: usize = 4000;
    assert_scales(
        slots_across_diamonds,
        COUNT,
        &[Pass::Promote],
        Pass::Promote,
        |count| count as u64,
    );
}

/// `count` loops one after another, each with one invariant product.
fn loops_in_sequence(count: usize) -> String {
    let mut text = Text::new("function @f(i32, i32) -> i32 external {\n");
    text.line(format_args!(
        "block0(v0: i32, v1: i32):\n    v2 = iconst.i32 0\n    jump block1(v2)"
    ));
    text.next = 3;
    for index in 0..count {
        let v = text.values(4);
        text.line(format_args!(
            "block{header}(v{v}: i32):\n    v{product} = imul.i32 v0, v1\n    v{sum} = iadd.i32 \
             v{v}, v{product}\n    v{test} = icmp.i32 slt v{sum}, v1\n    brif v{test}, \
             block{header}(v{sum}), block{exit}\nblock{exit}:\n    jump block{next}(v{sum})",
            header = 2 * index + 1,
            exit = 2 * index + 2,
            next = 2 * index + 3,
            product = v + 1,
            sum = v + 2,
            test = v + 3,
        ));
    }
    let v = text.values(1);
    text.line(format_args!(
        "block{}(v{v}: i32):\n    return v{v}\n}}",
        2 * count + 1
    ));
    text.out
}

#[test]
fn licm_walks_each_loop_not_the_function_for_each() {
    const COUNT: usize = 3000;
    assert_scales(
        loops_in_sequence,
        COUNT,
        &[Pass::Licm],
        Pass::Licm,
        |count| count as u64,
    );
}

/// A `switch` with `count` cases, each to a block of its own.
fn wide_switch(count: usize) -> String {
    let mut text = Text::new("function @sink(i32) external\nfunction @f(i32) external {\n");
    text.line(format_args!("block0(v0: i32):"));
    text.out.push_str("    switch v0, block1, [");
    for case in 0..count {
        let separator = if case == 0 { "" } else { ", " };
        write!(text.out, "{separator}{case}: block{}", case + 2).unwrap();
    }
    text.out.push_str("]\nblock1:\n    return\n");
    for case in 0..count {
        text.line(format_args!(
            "block{}:\n    call @sink(v0)\n    return",
            case + 2
        ));
    }
    text.out.push_str("}\n");
    text.out
}

#[test]
fn known_bits_finds_the_edge_of_each_switch_case_directly() {
    assert_scales(
        wide_switch,
        20_000,
        &[Pass::KnownBits],
        Pass::KnownBits,
        |_| 0,
    );
}

/// Two arms that each pass `count` values to one join, which adds them up
/// (`used`) or ignores them.
fn wide_join(count: usize, used: bool) -> String {
    let mut text = Text::new("function @f(i1, i32) -> i32 external {\n");
    text.line(format_args!(
        "block0(v0: i1, v1: i32):\n    brif v0, block1, block2"
    ));
    text.next = 2;
    let list = |first: usize, suffix: &str| {
        (0..count)
            .map(|index| format!("v{}{suffix}", first + index))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for (block, opcode) in [(1, "iadd"), (2, "xor")] {
        text.line(format_args!("block{block}:"));
        let first = text.values(count);
        for index in 0..count {
            let previous = if index == 0 { 1 } else { first + index - 1 };
            text.line(format_args!(
                "    v{} = {opcode}.i32 v{previous}, v1",
                first + index
            ));
        }
        text.line(format_args!("    jump block3({})", list(first, "")));
    }
    let params = text.values(count);
    text.line(format_args!("block3({}):", list(params, ": i32")));
    let mut sum = 1;
    if used {
        for index in 0..count {
            let v = text.values(1);
            text.line(format_args!(
                "    v{v} = iadd.i32 v{sum}, v{}",
                params + index
            ));
            sum = v;
        }
    }
    text.line(format_args!("    return v{sum}\n}}"));
    text.out
}

#[test]
fn sccp_revisits_one_parameter_for_one_argument() {
    assert_scales(
        |count| wide_join(count, true),
        8000,
        &[Pass::Sccp],
        Pass::Sccp,
        |_| 0,
    );
}

#[test]
fn dce_drops_the_dead_parameters_of_a_join_together() {
    const COUNT: usize = 30_000;
    assert_scales(
        |count| wide_join(count, false),
        COUNT,
        &[Pass::Dce],
        Pass::Dce,
        |count| count as u64,
    );
}

/// `count` additions of a constant to a running sum in the entry block:
/// `combine` joins each with the one before and adds a constant for it.
fn constant_additions(count: usize) -> String {
    let mut text = Text::new("function @f(i32) -> i32 external {\n");
    text.line(format_args!("block0(v0: i32):\n    v1 = iconst.i32 3"));
    text.next = 2;
    let mut sum = 0;
    for _ in 0..count {
        let v = text.values(1);
        text.line(format_args!("    v{v} = iadd.i32 v{sum}, v1"));
        sum = v;
    }
    text.line(format_args!("    return v{sum}\n}}"));
    text.out
}

#[test]
fn combine_adds_many_constants_without_moving_the_entry_block() {
    const COUNT: usize = 40_000;
    assert_scales(
        constant_additions,
        COUNT,
        &[Pass::Combine],
        Pass::Combine,
        |count| count as u64 - 1,
    );
}

/// A loop whose body steps one pointer `count` times with a store at each
/// step, and a load after it so that GVN keeps memory facts: entering the
/// header, GVN reads the body's stores before any of their addresses is
/// numbered.
fn pointer_steps_in_a_loop(count: usize) -> String {
    let mut text = Text::new("function @f(ptr, i32, i8) -> i8 external {\n");
    text.line(format_args!(
        "block0(v0: ptr, v1: i32, v2: i8):\n    v3 = iconst.i64 1\n    v4 = iconst.i32 1\n    \
         jump block1(v0, v1)\nblock1(v5: ptr, v6: i32):"
    ));
    text.next = 7;
    let mut pointer = 5;
    for _ in 0..count {
        let v = text.values(1);
        text.line(format_args!(
            "    v{v} = ptr_add inbounds v{pointer}, v3\n    store.i8 v2, v{v}, align 1"
        ));
        pointer = v;
    }
    let v = text.values(3);
    text.line(format_args!(
        "    v{v} = isub.i32 v6, v4\n    v{test} = icmp.i32 ne v{v}, v4\n    brif v{test}, \
         block1(v{pointer}, v{v}), block2\nblock2:\n    v{load} = load.i8 v0, align 1\n    return \
         v{load}\n}}",
        test = v + 1,
        load = v + 2,
    ));
    text.out
}

#[test]
fn gvn_follows_a_loop_bodys_pointer_steps_once_at_its_header() {
    assert_scales(
        pointer_steps_in_a_loop,
        8000,
        &[Pass::Gvn],
        Pass::Gvn,
        |_| 0,
    );
}

/// `count` scalar slots and one `switch` with two cases for each: the first
/// stores the slot and falls into the second, which loads it. Every slot
/// gets a parameter in a join of its own, with one edge from the `switch`.
fn slots_across_switch_cases(count: usize) -> String {
    let mut text = Text::new("function @sink(i32) external\nfunction @f(i32, i32) external {\n");
    for slot in 0..count {
        text.line(format_args!("    slot{slot} = stack_slot 4, align 4"));
    }
    text.line(format_args!("block0(v0: i32, v1: i32):"));
    text.next = 2;
    let addresses = text.values(count);
    for slot in 0..count {
        text.line(format_args!(
            "    v{v} = stack_addr slot{slot}\n    store.i32 v1, v{v}, align 4",
            v = addresses + slot
        ));
    }
    text.out.push_str("    switch v0, block1, [");
    for case in 0..2 * count {
        let separator = if case == 0 { "" } else { ", " };
        write!(text.out, "{separator}{case}: block{}", case + 2).unwrap();
    }
    text.out.push_str("]\nblock1:\n    return\n");
    for slot in 0..count {
        let x = text.values(1);
        let v = addresses + slot;
        text.line(format_args!(
            "block{}:\n    store.i32 v0, v{v}, align 4\n    jump block{}",
            2 * slot + 2,
            2 * slot + 3
        ));
        text.line(format_args!(
            "block{}:\n    v{x} = load.i32 v{v}, align 4\n    call @sink(v{x})\n    return",
            2 * slot + 3
        ));
    }
    text.out.push_str("}\n");
    text.out
}

#[test]
fn promote_passes_a_value_on_the_edges_into_each_join_only() {
    const COUNT: usize = 10_000;
    assert_scales(
        slots_across_switch_cases,
        COUNT,
        &[Pass::Promote],
        Pass::Promote,
        |count| count as u64,
    );
}

/// One `indirect_br` to `count` blocks that each loop on themselves: no
/// loop can get a preheader, and each must find that out from the
/// `indirect_br`s that list its own header.
fn addressed_loops(count: usize) -> String {
    let mut text = Text::new("function @f(ptr, i32, i32) -> i32 external {\n");
    for index in 0..count {
        text.line(format_args!(
            "    label{index} = block_label block{}",
            index + 1
        ));
    }
    text.out
        .push_str("block0(v0: ptr, v1: i32, v2: i32):\n    indirect_br v0, [");
    for index in 0..count {
        let separator = if index == 0 { "" } else { ", " };
        write!(text.out, "{separator}block{}", index + 1).unwrap();
    }
    text.out.push_str("]\n");
    text.next = 3;
    for index in 0..count {
        let v = text.values(2);
        text.line(format_args!(
            "block{header}:\n    v{v} = imul.i32 v1, v2\n    v{test} = icmp.i32 slt v{v}, v1\n    \
             brif v{test}, block{header}, block{exit}",
            header = index + 1,
            test = v + 1,
            exit = count + 1,
        ));
    }
    text.line(format_args!("block{}:\n    return v1\n}}", count + 1));
    text.out
}

#[test]
fn licm_finds_the_indirect_entries_of_each_header_directly() {
    assert_scales(addressed_loops, 80_000, &[Pass::Licm], Pass::Licm, |_| 0);
}

/// A pointer stepped `steps` times with eight stores of 16 bytes at each
/// step, and then, with `load`, a load through another pointer, for which
/// GVN has no fact to check against the stores.
fn wide_stores(steps: usize, load: bool) -> String {
    let mut text = Text::new("function @f(ptr, ptr, i128) -> i32 external {\n");
    text.line(format_args!(
        "block0(v0: ptr, v1: ptr, v2: i128):\n    v3 = iconst.i64 16\n    v4 = iconst.i32 0"
    ));
    text.next = 5;
    let mut pointer = 0;
    for _ in 0..steps {
        for _ in 0..8 {
            text.line(format_args!("    store.i128 v2, v{pointer}, align 16"));
        }
        let v = text.values(1);
        text.line(format_args!("    v{v} = ptr_add inbounds v{pointer}, v3"));
        pointer = v;
    }
    if load {
        let v = text.values(1);
        text.line(format_args!(
            "    v{v} = load.i32 v1, align 4\n    return v{v}\n}}"
        ));
    } else {
        text.line(format_args!("    return v4\n}}"));
    }
    text.out
}

#[test]
fn gvn_keeps_no_memory_facts_in_a_function_without_loads() {
    assert_scales(
        |steps| wide_stores(steps, false),
        60_000,
        &[Pass::Gvn],
        Pass::Gvn,
        |_| 0,
    );
}

/// The load makes GVN keep the stores, so this shape measures the cost of
/// each kept store rather than a growth rate: the reference is the same
/// pass on the same stores without the load, for which it keeps nothing.
#[test]
fn gvn_indexes_no_bytes_of_stores_before_a_load_asks_about_them() {
    const STEPS: usize = 20_000;
    let without = wide_stores(STEPS, false);
    assert_scales_against(
        &wide_stores(STEPS, true),
        &[Pass::Gvn],
        Pass::Gvn,
        0,
        GVN_INDEX_BOUND,
        || pass_time(&without, &[Pass::Gvn], Pass::Gvn, 0),
    );
}

/// The most processor time GVN may take on stores a load follows, as a
/// multiple of its time on the same stores without the load.
const GVN_INDEX_BOUND: f64 = 4.0;

/// A query whose answer decides the first of `count` joins, each of which
/// decides the next: a join's parameter is the answer's constant, its
/// comparison with that constant is true, and the branch past the call in
/// its arm passes the parameter on.
fn joins_decided_in_turn(count: usize) -> String {
    let mut text =
        Text::new("function @g(i32) -> i32 external\n\nfunction @f(i32) -> i32 external {\n");
    text.line(format_args!(
        "block0(v0: i32):\n    v1 = is_constant v0\n    v2 = zext.i32 v1\n    v3 = iconst.i32 \
         2\n    v4 = iadd.i32 v2, v3\n    jump block1(v4)"
    ));
    text.next = 5;
    for join in 0..count {
        let (block, arm, next) = (2 * join + 1, 2 * join + 2, 2 * join + 3);
        let v = text.values(3);
        text.line(format_args!(
            "block{block}(v{v}: i32):\n    v{c} = icmp.i32 eq v{v}, v3\n    brif v{c}, \
             block{next}(v{v}), block{arm}\nblock{arm}:\n    v{r} = call @g(v{v})\n    jump \
             block{next}(v{r})",
            c = v + 1,
            r = v + 2,
        ));
    }
    let v = text.values(1);
    text.line(format_args!(
        "block{}(v{v}: i32):\n    return v{v}\n}}",
        2 * count + 1
    ));
    text.out
}

/// Closing the queries is not a pass, so the test times it itself. Each
/// round of the closure decides one more join here; walking the whole
/// function in each round took 6.2 s for these 2,000 joins.
#[test]
fn the_closure_reads_only_what_each_round_changed() {
    assert_closes_every_join(joins_decided_in_turn, 2000, "closing joins");
}

/// [`joins_decided_in_turn`] with a `switch` that also jumps to each join
/// directly, passing the value the query decides, and has `others` more
/// cases that go to a block of their own: each round decides one more
/// join, whose candidates read the `switch`'s edge into it. Reading every
/// edge of the unchanged `switch` in each round took 2.5 s for 8,000 joins
/// from C in an unoptimized build.
fn switch_into_joins_decided_in_turn(count: usize, others: usize) -> String {
    let mut text =
        Text::new("function @g(i32) -> i32 external\n\nfunction @f(i32, i32) -> i32 external {\n");
    let end = 2 * count + 2;
    let mut cases = String::new();
    for join in 0..count {
        let separator = if join == 0 { "" } else { ", " };
        write!(cases, "{separator}{join}: block{}(v5)", 2 * join + 2).unwrap();
    }
    for other in count..count + others {
        write!(cases, ", {other}: block{}", end + 1).unwrap();
    }
    text.line(format_args!(
        "block0(v0: i32, v1: i32):\n    v2 = is_constant v0\n    v3 = zext.i32 v2\n    v4 = \
         iconst.i32 2\n    v5 = iadd.i32 v3, v4\n    switch v1, block1, [{cases}]\nblock1:\n    \
         jump block2(v5)"
    ));
    text.next = 6;
    for join in 0..count {
        let (block, arm, next) = (2 * join + 2, 2 * join + 3, 2 * join + 4);
        let v = text.values(3);
        text.line(format_args!(
            "block{block}(v{v}: i32):\n    v{c} = icmp.i32 eq v{v}, v4\n    brif v{c}, \
             block{next}(v{v}), block{arm}\nblock{arm}:\n    v{r} = call @g(v{v})\n    jump \
             block{next}(v{r})",
            c = v + 1,
            r = v + 2,
        ));
    }
    let v = text.values(1);
    text.line(format_args!(
        "block{end}(v{v}: i32):\n    return v{v}\nblock{}:\n    return v1\n}}",
        end + 1
    ));
    text.out
}

/// The closure reads the edges into each join it looks at, not every edge
/// of the blocks they come from.
#[test]
fn the_closure_reads_only_the_edges_into_each_candidate() {
    // Twenty other cases for each join, as the joins grow.
    assert_closes_every_join(
        |count| switch_into_joins_decided_in_turn(count, 20 * count),
        3000,
        "closing joins behind a switch of twenty times as many more cases",
    );
}

/// Closes the queries of `shape` at `size` and at a quarter of it, which
/// must decide every join, in at most eight times the processor time at the
/// quarter.
fn assert_closes_every_join(shape: impl Fn(usize) -> String, size: usize, what: &str) {
    assert_linear_cost(what, size, |size| {
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse(&arena, &shape(size));
        assert_verifies(&module, "the stress function");
        let time = cost(what, || resolve_constant_queries(&mut module, &scratch));
        assert_verifies(&module, "the closed stress function");
        let text = module.to_string();
        assert!(
            !text.contains("call @g") && !text.contains("is_constant"),
            "every join was decided:\n{text}"
        );
        time
    });
}
