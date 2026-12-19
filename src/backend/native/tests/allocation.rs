//! Register allocation: calls, pressure, fixed registers and copies, and
//! the allocation checker. `rewrite` runs the checker on every function in
//! debug builds; these tests check where values land, and that the checker
//! rejects allocations broken on purpose.

use std::fmt::Write as _;

use super::{
    assembly,
    check_corrupted,
    function_text,
    spilled,
    with_allocation,
    with_selection,
};
use crate::{
    backend::native::{
        conv::{
            self,
            CallConv,
        },
        mir::{
            Base,
            FrameObject,
            Index,
            MFunction,
            MInst,
            Mem,
            Operand,
            PReg,
            PRegSet,
            Reg,
            VReg,
            Width,
        },
        regalloc::{
            self,
            Allocation,
            CheckError,
            ErrorKind,
            INSERTED,
            Loc,
            Location,
            Value,
            check,
        },
    },
    ir::Entity,
    target::Target,
    util::bump::Bump,
};

#[test]
fn values_live_across_calls_avoid_caller_saved_registers() {
    let ir = "abi lowered
function @g() -> i64 external
function @f(i64) -> i64 external {
block0(v0: i64):
    v1 = call @g()
    v2 = call @g()
    v3 = iadd.i64 v0, v1
    v4 = iadd.i64 v3, v2
    return v4
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let conv = CallConv::of(target);
        with_allocation(ir, "f", target, |_, func, allocation| {
            // The parameter's register: the destination of the first copy
            // out of the argument register.
            let MInst::Mov {
                dst: Reg::Virt(param),
                ..
            } = func.blocks[0].insts[0]
            else {
                panic!("the entry begins with the parameter copy");
            };
            let call = func.blocks[0]
                .insts
                .iter()
                .position(|inst| matches!(inst, MInst::Call { .. }))
                .expect("the entry calls");
            let at_clobber = u32::try_from(2 * call + 1).unwrap();
            match allocation.location(param, at_clobber) {
                | Location::Reg(register) => assert!(
                    conv.callee_saved.contains(register),
                    "{target:?}: the parameter lives across calls in {register:?}"
                ),
                | Location::Spill(_) => {},
                | Location::None => panic!("the parameter has no location"),
            }
        });
    }
}

#[test]
fn pressure_beyond_the_registers_spills() {
    // Twenty values loaded before any is combined: more than the thirteen
    // allocatable registers.
    let mut ir = String::from(
        "abi lowered
function @f(ptr) -> i64 external {
block0(v0: ptr):
",
    );
    for index in 0..20 {
        writeln!(
            ir,
            "    v{} = iconst.i64 {}\n    v{} = ptr_add v0, v{}\n    v{} = load.i64 v{}, align 8",
            3 * index + 1,
            8 * index,
            3 * index + 2,
            3 * index + 1,
            3 * index + 3,
            3 * index + 2,
        )
        .unwrap();
    }
    let mut sum = 3;
    for (next, index) in (61..).zip(1..20) {
        writeln!(ir, "    v{next} = iadd.i64 v{sum}, v{}", 3 * index + 3).unwrap();
        sum = next;
    }
    writeln!(ir, "    return v{sum}\n}}").unwrap();
    with_allocation(&ir, "f", Target::LinuxGnu, |_, func, allocation| {
        assert!(allocation.spill_slots > 0, "{ir}");
        assert_eq!(allocation.fallbacks, 0, "every use gets a register");
        let in_registers = (0..func.vreg_count())
            .filter(|&index| {
                allocation
                    .locations(VReg::new(index))
                    .any(|location| matches!(location, Location::Reg(_)))
            })
            .count();
        assert!(in_registers > 10, "most values still get registers");
    });
    let text = assembly(&ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("(%rsp)"),
        "spilled values live in the frame:\n{f}"
    );
}

#[test]
fn a_divisor_never_shares_the_dividend_registers() {
    let ir = "abi lowered
function @f(i64, i64) -> i64 external {
block0(v0: i64, v1: i64):
    v2 = sdiv.i64 v0, v1
    v3 = srem.i64 v0, v1
    v4 = iadd.i64 v2, v3
    return v4
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        with_allocation(ir, "f", target, |_, func, allocation| {
            for (index, inst) in func.blocks[0].insts.iter().enumerate() {
                if let MInst::Div {
                    divisor: Reg::Virt(divisor),
                    ..
                } = *inst
                {
                    let position = u32::try_from(2 * index).unwrap();
                    let Location::Reg(register) = allocation.location(divisor, position) else {
                        continue;
                    };
                    assert!(
                        register != PReg::Rax && register != PReg::Rdx,
                        "{target:?}: the divisor is in {register:?}"
                    );
                }
            }
        });
    }
}

#[test]
fn swapped_block_arguments_go_through_a_temporary() {
    let ir = "abi lowered
function @f(i32, i32, i32) -> i32 external {
block0(v0: i32, v1: i32, v2: i32):
    jump block1(v0, v1, v2)
block1(v3: i32, v4: i32, v5: i32):
    v6 = iconst.i32 0
    v7 = icmp.i32 sgt v5, v6
    v8 = iconst.i32 1
    v9 = isub.i32 v5, v8
    brif v7, block2, block3
block2:
    jump block1(v4, v3, v9)
block3:
    v10 = iconst.i32 10
    v11 = imul.i32 v3, v10
    v12 = iadd.i32 v11, v4
    return v12
}
";
    with_allocation(ir, "f", Target::LinuxGnu, |_, func, _| {
        // The back edge's block copies three values, one of them twice
        // through the temporary that breaks the swap cycle.
        let copies = func
            .blocks
            .iter()
            .map(|block| {
                block
                    .insts
                    .iter()
                    .filter(|inst| {
                        matches!(
                            inst,
                            MInst::Mov {
                                dst: Reg::Virt(_),
                                src: Operand::Reg(Reg::Virt(_)),
                                ..
                            }
                        )
                    })
                    .count()
            })
            .max()
            .unwrap();
        assert!(copies >= 4, "{copies}");
    });
}

/// A function whose parameter lives across two calls.
const ACROSS_CALLS: &str = "abi lowered
function @g() -> i64 external
function @f(i64) -> i64 external {
block0(v0: i64):
    v1 = call @g()
    v2 = call @g()
    v3 = iadd.i64 v0, v1
    v4 = iadd.i64 v3, v2
    return v4
}
";

#[test]
fn the_checker_accepts_the_allocator_s_work() {
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        _ = check_corrupted(ACROSS_CALLS, "f", target, |_, _| {}).unwrap();
    }
}

/// A function of `statements` statements, each of which calls `f(a)`
/// `CALLS` times and only then adds the results to `sink`: each result
/// but the last lives across the calls after it.
fn results_live_across_calls(statements: usize) -> String {
    const CALLS: usize = 12;
    let mut ir = String::from(
        "abi lowered
global @a external size 4, align 4 = bytes \"0000803f\"
global @sink external size 4, align 4 = zero
function @f(f32) -> f32 external
function @main() -> i32 external {
block0:
",
    );
    let mut next = 0;
    let mut fresh = || {
        next += 1;
        next - 1
    };
    for _ in 0..statements {
        let mut results = [0; CALLS];
        for result in &mut results {
            let (address, value) = (fresh(), fresh());
            *result = fresh();
            writeln!(ir, "    v{address} = global_addr @a").unwrap();
            writeln!(ir, "    v{value} = load.f32 volatile v{address}, align 4").unwrap();
            writeln!(ir, "    v{result} = call @f(v{value})").unwrap();
        }
        let mut sum = results[0];
        for &result in &results[1..] {
            let total = fresh();
            writeln!(ir, "    v{total} = fadd.f32 v{sum}, v{result}").unwrap();
            sum = total;
        }
        let (address, old, new) = (fresh(), fresh(), fresh());
        writeln!(ir, "    v{address} = global_addr @sink").unwrap();
        writeln!(ir, "    v{old} = load.f32 v{address}, align 4").unwrap();
        writeln!(ir, "    v{new} = fadd.f32 v{old}, v{sum}").unwrap();
        writeln!(ir, "    store.f32 v{new}, v{address}, align 4").unwrap();
    }
    let zero = fresh();
    writeln!(ir, "    v{zero} = iconst.i32 0\n    return v{zero}\n}}").unwrap();
    ir
}

#[test]
fn the_checker_s_state_does_not_grow_with_the_function() {
    // Eleven results live across a call: more than either convention
    // keeps in callee-saved SSE registers (none on System V, %xmm6 to
    // %xmm13 on Win64), so every statement spills some, each to a slot of
    // its own. If the checker kept the facts about values that died there,
    // its state would grow with the function, and so would the cost of
    // each instruction: checking would take quadratic time.
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let state = |statements| {
            check_corrupted(
                &results_live_across_calls(statements),
                "main",
                target,
                |_, _| {},
            )
            .unwrap()
        };
        let (short, long) = (state(8), state(256));
        assert!(
            long <= short,
            "{target:?}: the largest state grew from {short} facts to {long}"
        );
    }
}

/// A function that loads `values` integers, all of which stay live until
/// a chain of additions sums them at the end: more values live at once
/// than there are registers, so most are spilled, each to its own slot.
fn values_live_at_once(values: usize) -> String {
    let mut ir = String::from(
        "abi lowered
global @a external size 8, align 8 = zero
function @main() -> i64 external {
block0:
    v0 = global_addr @a
",
    );
    for value in 1..=values {
        writeln!(ir, "    v{value} = load.i64 volatile v0, align 8").unwrap();
    }
    let mut sum = 1;
    for value in 2..=values {
        let total = values + value - 1;
        writeln!(ir, "    v{total} = iadd.i64 v{sum}, v{value}").unwrap();
        sum = total;
    }
    writeln!(ir, "    return v{sum}\n}}").unwrap();
    ir
}

#[test]
fn the_checker_takes_linear_time_in_the_values_live_at_once() {
    use crate::test_support::processor_time::{
        assert_linear_cost,
        processor_time,
    };
    // The checker's state holds a fact per live value; each instruction
    // once filtered the whole state, so `n` values live at once cost `n`
    // per instruction and the check took time quadratic in `n`.
    assert_linear_cost("checking values live at once", 16_384, |values| {
        let ir = values_live_at_once(values);
        with_selection(&ir, "main", Target::LinuxGnu, |_, mut func, scratch| {
            let allocation = regalloc::allocate(&mut func, CallConv::of(Target::LinuxGnu), scratch);
            let (result, time) = processor_time(format_args!("{values} live values"), || {
                regalloc::rewrite_checked(&mut func, &allocation, scratch)
            });
            let largest = result.unwrap();
            assert!(
                largest >= values / 2,
                "{largest} facts for {values} live values"
            );
            time
        })
    });
}

/// `statements` copies of `if (x > i) s += h(s, i); else t = h(t, i);` as
/// a function of three blocks per statement, in each of which only `x`,
/// `s` and `t` are live, while the function's registers grow with its
/// length.
fn branch_per_statement(statements: usize) -> String {
    let mut ir = String::from(
        "abi lowered
function @h(i32, i32) -> i32 external
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 1
    jump block1(v1, v2)
",
    );
    let mut next = 3;
    let mut fresh = || {
        next += 1;
        next - 1
    };
    for statement in 0..statements {
        let (join, then, other, after) = (
            3 * statement + 1,
            3 * statement + 2,
            3 * statement + 3,
            3 * statement + 4,
        );
        let (s, t, bound, test) = (fresh(), fresh(), fresh(), fresh());
        writeln!(ir, "block{join}(v{s}: i32, v{t}: i32):").unwrap();
        writeln!(ir, "    v{bound} = iconst.i32 {statement}").unwrap();
        writeln!(ir, "    v{test} = icmp.i32 sgt v0, v{bound}").unwrap();
        writeln!(ir, "    brif v{test}, block{then}, block{other}").unwrap();
        let (constant, result, sum) = (fresh(), fresh(), fresh());
        writeln!(ir, "block{then}:").unwrap();
        writeln!(ir, "    v{constant} = iconst.i32 {statement}").unwrap();
        writeln!(ir, "    v{result} = call @h(v{s}, v{constant})").unwrap();
        writeln!(ir, "    v{sum} = iadd.i32 v{s}, v{result}").unwrap();
        writeln!(ir, "    jump block{after}(v{sum}, v{t})").unwrap();
        let (constant, result) = (fresh(), fresh());
        writeln!(ir, "block{other}:").unwrap();
        writeln!(ir, "    v{constant} = iconst.i32 {statement}").unwrap();
        writeln!(ir, "    v{result} = call @h(v{t}, v{constant})").unwrap();
        writeln!(ir, "    jump block{after}(v{s}, v{result})").unwrap();
    }
    let (s, t, sum) = (fresh(), fresh(), fresh());
    writeln!(
        ir,
        "block{}(v{s}: i32, v{t}: i32):\n    v{sum} = iadd.i32 v{s}, v{t}\n    return v{sum}\n}}",
        3 * statements + 1
    )
    .unwrap();
    ir
}

#[test]
fn liveness_grows_with_the_live_sets_not_blocks_times_registers() {
    // Each statement adds three blocks and a dozen registers but keeps
    // the live sets the same, so the sets' storage and the work to solve
    // them must grow in proportion to the statements: 16-fold from 16 to
    // 256 statements, bounded here at twice that. Sets with a bit per
    // register in every block would grow with blocks × registers, about
    // 256-fold.
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let size = |statements| {
            with_selection(
                &branch_per_statement(statements),
                "f",
                target,
                |_, mut func, scratch| regalloc::liveness_size(&mut func, scratch),
            )
        };
        let ((short_stored, short_steps), (long_stored, long_steps)) = (size(16), size(256));
        assert!(
            long_stored <= 32 * short_stored && long_steps <= 32 * short_steps,
            "{target:?}: from 16 to 256 statements the live-in sets grew from {short_stored} to \
             {long_stored} registers and the work from {short_steps} to {long_steps} steps"
        );
    }
}

#[test]
fn allocation_takes_space_in_proportion_to_the_function() {
    // Coalescing joins each statement's `s` and `t` to the previous
    // statement's, which their block arguments copy, so each of the two
    // representatives absorbs an interval per statement. Rebuilding the
    // representative's lists at every join would leave a copy of them in
    // the arena each time, and per-block sets with a bit per register
    // would also grow with blocks × registers: either takes quadratic
    // space. Linear space grows 16-fold from 64 to 1024 statements,
    // bounded here at twice that; the old joins grew it 142-fold.
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let used = |statements| {
            with_selection(
                &branch_per_statement(statements),
                "f",
                target,
                |_, mut func, scratch| {
                    let before = scratch.used();
                    let _allocation = regalloc::allocate(&mut func, CallConv::of(target), scratch);
                    scratch.used() - before
                },
            )
        };
        let (short, long) = (used(64), used(1024));
        assert!(
            long <= 32 * short,
            "{target:?}: from 64 to 1024 statements allocation grew from {short} to {long} bytes"
        );
    }
}

#[test]
fn the_checker_rejects_a_value_left_in_a_clobbered_register() {
    let result = check_corrupted(ACROSS_CALLS, "f", Target::LinuxGnu, |func, allocation| {
        let MInst::Mov {
            dst: Reg::Virt(param),
            ..
        } = func.blocks[0].insts[0]
        else {
            panic!("the entry begins with the parameter copy");
        };
        allocation.force(param, Location::Reg(PReg::Rcx));
    });
    let error = result.expect_err("%rcx does not survive the call");
    assert!(matches!(error.kind, ErrorKind::Missing { .. }), "{error}");
}

#[test]
fn the_checker_rejects_two_live_values_in_one_register() {
    let ir = "abi lowered
function @f(i64, i64) -> i64 external {
block0(v0: i64, v1: i64):
    v2 = imul.i64 v0, v1
    v3 = iadd.i64 v2, v0
    v4 = isub.i64 v3, v1
    return v4
}
";
    let result = check_corrupted(ir, "f", Target::LinuxGnu, |func, allocation| {
        // Put every virtual register in %rbx.
        for index in 0..func.vreg_count() {
            allocation.force(VReg::new(index), Location::Reg(PReg::Rbx));
        }
    });
    let error = result.expect_err("the parameters overlap");
    assert!(matches!(error.kind, ErrorKind::Missing { .. }), "{error}");
}

#[test]
fn the_checker_rejects_a_value_in_the_wrong_class() {
    let result = check_corrupted(ACROSS_CALLS, "f", Target::LinuxGnu, |func, allocation| {
        let MInst::Mov {
            dst: Reg::Virt(param),
            ..
        } = func.blocks[0].insts[0]
        else {
            panic!("the entry begins with the parameter copy");
        };
        allocation.force(param, Location::Reg(PReg::Xmm9));
    });
    let error = result.expect_err("a general value cannot live in %xmm9");
    assert!(matches!(error.kind, ErrorKind::Shape), "{error}");
}

#[test]
fn the_checker_rejects_a_spill_slot_shared_by_live_values() {
    let ir = "abi lowered
function @f(i64, i64) -> i64 external {
block0(v0: i64, v1: i64):
    v2 = iadd.i64 v0, v1
    v3 = isub.i64 v2, v0
    v4 = imul.i64 v3, v1
    return v4
}
";
    let result = check_corrupted(ir, "f", Target::LinuxGnu, |func, allocation| {
        for index in 0..func.vreg_count() {
            allocation.force(VReg::new(index), Location::Spill(0));
        }
        allocation.spill_slots = 1;
    });
    let error = result.expect_err("the values overwrite each other's slot");
    assert!(matches!(error.kind, ErrorKind::Missing { .. }), "{error}");
}

#[test]
fn a_loop_counter_is_updated_in_place() {
    // `i + 1` is `mov t, i; add t, 1` and the back edge copies `t` into
    // `i`: coalescing gives all three one register, so the loop has no
    // register-to-register moves.
    let ir = "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1(v1, v1)
block1(v2: i32, v3: i32):
    v4 = icmp.i32 slt v2, v0
    brif v4, block2, block3
block2:
    v5 = iadd.i32 v3, v2
    v6 = iconst.i32 1
    v7 = iadd.i32 v2, v6
    jump block1(v7, v5)
block3:
    return v3
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let text = assembly(ir, target);
        let f = function_text(&text, "f");
        let moves = f
            .lines()
            .filter(|line| {
                let mut parts = line.split_whitespace();
                parts.next().is_some_and(|op| op.starts_with("mov"))
                    && parts.next().is_some_and(|operands| {
                        operands.starts_with('%') && !operands.contains('(')
                    })
                    && parts.next().is_some_and(|operand| operand.starts_with('%'))
            })
            .count();
        // Only the result's copy into %eax may remain.
        assert!(moves <= 1, "{target:?}:\n{f}");
        assert!(f.contains("addl\t$1, %"), "{target:?}:\n{f}");
        // The back edge tests the condition itself.
        assert!(!f.contains("\tjmp\t"), "{target:?}:\n{f}");
    }
}

#[test]
fn pressure_spills_only_around_the_values_needed_later() {
    // Thirty values are loaded, then summed in reverse: every use still
    // gets a register, by reloading the spilled values.
    let mut ir = String::from(
        "abi lowered
function @f(ptr) -> i64 external {
block0(v0: ptr):
",
    );
    for index in 0..30 {
        writeln!(
            ir,
            "    v{} = iconst.i64 {}\n    v{} = ptr_add v0, v{}\n    v{} = load.i64 v{}, align 8",
            3 * index + 1,
            8 * index,
            3 * index + 2,
            3 * index + 1,
            3 * index + 3,
            3 * index + 2,
        )
        .unwrap();
    }
    let mut sum = 3 * 29 + 3;
    for (next, index) in (91..).zip((0..29).rev()) {
        writeln!(ir, "    v{next} = iadd.i64 v{sum}, v{}", 3 * index + 3).unwrap();
        sum = next;
    }
    writeln!(ir, "    return v{sum}\n}}").unwrap();
    with_allocation(&ir, "f", Target::LinuxGnu, |_, _, allocation| {
        assert!(allocation.spill_slots > 0, "{ir}");
        assert_eq!(allocation.fallbacks, 0, "every use gets a register");
    });
    let text = assembly(&ir, Target::LinuxGnu);
    assert!(
        !function_text(&text, "f").contains("%r11"),
        "no scratch register"
    );
}

#[test]
fn a_loop_whose_exit_comes_first_branches_back_on_its_test() {
    // The exit block lies between the header and the latch, so the copied
    // test cannot fall through; its branch is turned to take the back edge.
    let ir = "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1(v1, v1)
block1(v2: i32, v3: i32):
    v4 = icmp.i32 sge v2, v0
    brif v4, block2, block3
block2:
    return v3
block3:
    v5 = iadd.i32 v3, v2
    v6 = iconst.i32 1
    v7 = iadd.i32 v2, v6
    jump block1(v7, v5)
}
";
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    // The latch ends in `jl` back to itself, then the exit's `jmp`.
    let latch = f.rfind("\tjl\t").expect(f);
    assert!(f[latch..].contains("\tjmp\t"), "{f}");
}

/// Instruction forms with their operands, each in a function whose every
/// value [`spilled`] puts in a spill slot: the ones naming three general
/// registers (an indexed address's base and index and a third), and the
/// others that name two of a class besides fixed registers.
const FORMS: &[(&str, &str)] = &[
    (
        "indexed store",
        "
function @f(ptr, i64, i64) external {
block0(v0: ptr, v1: i64, v2: i64):
    v3 = iconst.i64 8
    v4 = imul.i64 v1, v3
    v5 = ptr_add v0, v4
    store.i64 v2, v5, align 8
    return
}",
    ),
    (
        "narrow indexed store with a displacement",
        "
function @f(ptr, i64, i32) external {
block0(v0: ptr, v1: i64, v2: i32):
    v3 = iconst.i64 4
    v4 = imul.i64 v1, v3
    v5 = ptr_add v0, v4
    v6 = iconst.i64 12
    v7 = ptr_add v5, v6
    store.i32 v2, v7, align 4
    v8 = trunc.i8 v2
    store.i8 v8, v7, align 1
    return
}",
    ),
    (
        "indexed loads",
        "
function @f(ptr, i64) -> i64 external {
block0(v0: ptr, v1: i64):
    v2 = iconst.i64 2
    v3 = imul.i64 v1, v2
    v4 = ptr_add v0, v3
    v5 = load.i16 v4, align 2
    v6 = sext.i64 v5
    v7 = load.i64 v4, align 8
    v8 = iadd.i64 v6, v7
    return v8
}",
    ),
    (
        "indexed address",
        "
function @f(ptr, i64) -> ptr external {
block0(v0: ptr, v1: i64):
    v2 = iconst.i64 8
    v3 = imul.i64 v1, v2
    v4 = ptr_add v0, v3
    return v4
}",
    ),
    (
        "indexed read-modify-write",
        "
function @f(ptr, i64, i64) external {
block0(v0: ptr, v1: i64, v2: i64):
    v3 = iconst.i64 8
    v4 = imul.i64 v1, v3
    v5 = ptr_add v0, v4
    v6 = load.i64 v5, align 8
    v7 = iadd.i64 v6, v2
    store.i64 v7, v5, align 8
    return
}",
    ),
    (
        "indexed SSE store and load",
        "
function @f(ptr, i64, f64) -> f64 external {
block0(v0: ptr, v1: i64, v2: f64):
    v3 = iconst.i64 8
    v4 = imul.i64 v1, v3
    v5 = ptr_add v0, v4
    store.f64 v2, v5, align 8
    v6 = load.f64 v5, align 8
    v7 = fadd.f64 v6, v2
    return v7
}",
    ),
    (
        "indexed i128 store",
        "
function @f(ptr, i64, i64) external {
block0(v0: ptr, v1: i64, v2: i64):
    v3 = iconst.i64 1
    v4 = shl.i64 v1, v3
    v5 = ptr_add v0, v4
    v6 = sext.i128 v2
    store.i128 v6, v5, align 16
    return
}",
    ),
    (
        "shifts by %cl, single and double",
        "
function @f(i64, i64, i64) -> i64 external {
block0(v0: i64, v1: i64, v2: i64):
    v3 = zext.i128 v0
    v4 = zext.i128 v2
    v5 = shl.i128 v3, v4
    v6 = iconst.i128 64
    v7 = lshr.i128 v5, v6
    v8 = trunc.i64 v7
    v9 = ashr.i64 v1, v2
    v10 = iadd.i64 v8, v9
    return v10
}",
    ),
    (
        "division",
        "
function @f(i64, i64, i32, i32) -> i64 external {
block0(v0: i64, v1: i64, v2: i32, v3: i32):
    v4 = sdiv.i64 v0, v1
    v5 = srem.i64 v0, v1
    v6 = udiv.i32 v2, v3
    v7 = zext.i64 v6
    v8 = iadd.i64 v4, v5
    v9 = iadd.i64 v8, v7
    return v9
}",
    ),
    (
        "multiplications and selects",
        "
function @f(i64, i64, i64) -> i64 external {
block0(v0: i64, v1: i64, v2: i64):
    v3 = iconst.i64 1000003
    v4 = imul.i64 v0, v3
    v5 = imul.i64 v4, v1
    v6 = icmp.i64 ult v0, v1
    v7 = select.i64 v6, v5, v2
    return v7
}",
    ),
    (
        "bit operations",
        "
function @f(i64, i64) -> i64 external {
block0(v0: i64, v1: i64):
    v2 = clz.i64 v0
    v3 = ctz.i64 v1
    v4 = bswap.i64 v0
    v5 = iadd.i64 v2, v3
    v6 = xor.i64 v5, v4
    return v6
}",
    ),
    (
        "float compares and conversions",
        "
function @f(f64, f64, i64) -> i64 external {
block0(v0: f64, v1: f64, v2: i64):
    v3 = fcmp.f64 olt v0, v1
    v4 = sitofp.f64 v2
    v5 = fmul.f64 v4, v0
    v6 = fptosi.i64 v5
    v7 = zext.i64 v3
    v8 = iadd.i64 v6, v7
    return v8
}",
    ),
];

#[test]
fn every_operand_of_every_form_can_be_spilled() {
    for (form, function) in FORMS {
        let ir = format!("abi lowered{function}\n");
        for target in [Target::LinuxGnu, Target::WindowsGnu] {
            // The checker proves the rewrite in debug builds; a form that
            // needed a third scratch register would panic.
            let text = spilled(&ir, target);
            assert!(
                function_text(&text, "f").contains("(%rsp)"),
                "{form}, {target:?}: every value is in a slot:\n{text}"
            );
        }
    }
}

#[test]
fn an_indexed_store_of_three_spilled_registers_computes_its_address_first() {
    // Review of stage 4, finding 1: the base, the index and the stored
    // value all in spill slots. The address goes into %r11 with a `lea`, and
    // %r10 is then free for the value.
    let ir = format!("abi lowered{}\n", FORMS[0].1);
    let text = spilled(&ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    let lea = f
        .find("\tleaq\t(%r11,%r10,8), %r11\n")
        .unwrap_or_else(|| panic!("{f}"));
    assert!(
        f[lea..].contains("(%rsp), %r10\n\tmovq\t%r10, (%r11)\n"),
        "the value is reloaded into %r10 and stored through %r11:\n{f}"
    );
    // A narrow store keeps its displacement on the instruction.
    let ir = format!("abi lowered{}\n", FORMS[1].1);
    let text = spilled(&ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains("\tleaq\t(%r11,%r10,4), %r11\n"), "{f}");
    assert!(f.contains("\tmovl\t%r10d, 12(%r11)\n"), "{f}");
    assert!(f.contains("\tmovb\t%r10b, 12(%r11)\n"), "{f}");
}

#[test]
fn an_indexed_load_into_a_spilled_register_reuses_a_scratch_register() {
    // Two spilled reads and a spilled result: the load writes the register
    // its base came in, after reading it.
    let ir = format!("abi lowered{}\n", FORMS[2].1);
    let text = spilled(&ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert_eq!(f.matches("(%r11,%r10,2), %r11").count(), 2, "{f}");
    assert!(!f.contains("leaq"), "two scratch registers suffice:\n{f}");
}

/// Checks the program `v0..v2 = %rdi, %rsi, %rdx; store v2, 16(v0, v1, 8)`
/// against its rewrite with all three spilled, the address computed into
/// %r11 first, after `mutate` changed the rewrite and its origins. With
/// `rebase`, the program sets `v0 = %rcx` just before the store, and the
/// rewrite does so between the `lea` and the store.
fn check_indexed_store(
    rebase: bool,
    mutate: impl FnOnce(&mut Vec<MInst>, &mut Vec<u32>),
) -> Result<(), Box<CheckError>> {
    let arena = Bump::new();
    let mut func = MFunction::new_in(&arena);
    let block = func.block(&arena);
    let [base, index, value] = [func.vreg(), func.vreg(), func.vreg()];
    let copy = |dst: VReg, src: PReg| MInst::Mov {
        width: Width::B64,
        dst:   Reg::Virt(dst),
        src:   Operand::Reg(Reg::Phys(src)),
    };
    let indexed = |base: Reg, index: Reg, scale: u8, disp: i32| Mem {
        base: Base::Reg(base),
        index: Some(Index { reg: index, scale }),
        disp,
    };
    let mut original = vec![
        copy(base, PReg::Rdi),
        copy(index, PReg::Rsi),
        copy(value, PReg::Rdx),
        MInst::Store {
            width: Width::B64,
            dst:   indexed(Reg::Virt(base), Reg::Virt(index), 8, 16),
            src:   Operand::Reg(Reg::Virt(value)),
        },
        MInst::Ret {
            uses: PRegSet::EMPTY,
        },
    ];
    let slot = |slot: u32| Mem::new(Base::Frame(FrameObject::Spill(slot)), 0);
    let spill = |slot_index: u32, src: PReg| MInst::Store {
        width: Width::B64,
        dst:   slot(slot_index),
        src:   Operand::Reg(Reg::Phys(src)),
    };
    let reload = |dst: PReg, slot_index: u32| MInst::Mov {
        width: Width::B64,
        dst:   Reg::Phys(dst),
        src:   Operand::Mem(slot(slot_index)),
    };
    let (r10, r11) = (Reg::Phys(PReg::R10), Reg::Phys(PReg::R11));
    let mut rewritten = vec![
        spill(0, PReg::Rdi),
        spill(1, PReg::Rsi),
        spill(2, PReg::Rdx),
        reload(PReg::R11, 0),
        reload(PReg::R10, 1),
        MInst::Lea {
            dst:  r11,
            addr: indexed(r11, r10, 8, 0),
        },
        reload(PReg::R10, 2),
        MInst::Store {
            width: Width::B64,
            dst:   Mem::new(Base::Reg(r11), 16),
            src:   Operand::Reg(r10),
        },
        MInst::Ret {
            uses: PRegSet::EMPTY,
        },
    ];
    let mut origins = vec![0, 1, 2, INSERTED, INSERTED, INSERTED, INSERTED, 3, 4];
    if rebase {
        original.insert(3, copy(base, PReg::Rcx));
        rewritten.insert(6, spill(0, PReg::Rcx));
        origins = vec![0, 1, 2, INSERTED, INSERTED, INSERTED, 3, INSERTED, 4, 5];
    }
    mutate(&mut rewritten, &mut origins);
    func.blocks[block.index()].insts.extend(rewritten);
    check(&func, &[&original[..]], &[&origins[..]], &arena)
        .map(drop)
        .map_err(|error| Box::new(*error))
}

#[test]
fn the_checker_accepts_an_address_computed_ahead() {
    check_indexed_store(false, |_, _| {}).unwrap();
}

#[test]
fn the_checker_rejects_an_address_of_the_wrong_values() {
    // Base and index swapped: the address of other values.
    let error = check_indexed_store(false, |rewritten, _| {
        rewritten[3] = MInst::Mov {
            width: Width::B64,
            dst:   Reg::Phys(PReg::R11),
            src:   Operand::Mem(Mem::new(Base::Frame(FrameObject::Spill(1)), 0)),
        };
        rewritten[4] = MInst::Mov {
            width: Width::B64,
            dst:   Reg::Phys(PReg::R10),
            src:   Operand::Mem(Mem::new(Base::Frame(FrameObject::Spill(0)), 0)),
        };
    })
    .expect_err("the index is not the base");
    assert!(
        matches!(
            error.kind,
            ErrorKind::Missing {
                value: Value::Address { .. },
                ..
            }
        ),
        "{error}"
    );
    // Another scale.
    let error = check_indexed_store(false, |rewritten, _| {
        let MInst::Lea { addr, .. } = &mut rewritten[5] else {
            unreachable!()
        };
        addr.index = addr.index.map(|index| Index { scale: 4, ..index });
    })
    .expect_err("the scale differs");
    assert!(matches!(error.kind, ErrorKind::Missing { .. }), "{error}");
    // Another displacement.
    let error = check_indexed_store(false, |rewritten, _| {
        let MInst::Store { dst, .. } = &mut rewritten[7] else {
            unreachable!()
        };
        dst.disp = 8;
    })
    .expect_err("the displacement differs");
    assert!(matches!(error.kind, ErrorKind::Shape), "{error}");
}

#[test]
fn the_checker_rejects_an_address_whose_base_changed() {
    // The program sets the base again between the `lea` and the store, so
    // the address in %r11 is of its old value.
    let error = check_indexed_store(true, |_, _| {}).expect_err("the address is stale");
    assert!(
        matches!(
            error.kind,
            ErrorKind::Missing {
                value: Value::Address { .. },
                ..
            }
        ),
        "{error}"
    );
    // Computed after the new base is in its slot, it is the right one.
    check_indexed_store(true, |rewritten, origins| {
        let rebase = rewritten.remove(6);
        rewritten.insert(3, rebase);
        let origin = origins.remove(6);
        origins.insert(3, origin);
    })
    .unwrap();
}

#[test]
fn an_inserted_lea_with_a_displacement_is_not_a_move() {
    let error = check_indexed_store(false, |rewritten, _| {
        let MInst::Lea { addr, .. } = &mut rewritten[5] else {
            unreachable!()
        };
        addr.disp = 16;
    })
    .expect_err("only a plain sum is an address");
    assert!(matches!(error.kind, ErrorKind::NotAMove), "{error}");
}

/// An unsigned 64-bit conversion picks its 2^63 adjustment with a `cmov`
/// that reads the flags of the comparison before it, so whatever the
/// allocation puts between the two, reloads included, must leave the flags
/// alone: only moves.
#[test]
fn the_flags_of_a_conversion_compare_reach_its_cmov_when_spilled() {
    let ir = "abi lowered
function @from_wide(ptr) -> i64 external {
block0(v0: ptr):
    v1 = load.f80 v0, align 16
    v2 = fptoui.i64 v1
    return v2
}
function @from_double(f64) -> i64 external {
block0(v0: f64):
    v1 = fptoui.i64 v0
    return v1
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        for text in [assembly(ir, target), spilled(ir, target)] {
            for (name, compare, pick) in [
                ("from_wide", "\tfucomip\t", "\tcmovbeq\t"),
                ("from_double", "\tucomisd\t", "\tcmovaeq\t"),
            ] {
                let f = function_text(&text, name);
                let from = f.find(compare).unwrap_or_else(|| panic!("{f}"));
                let to = from + f[from..].find(pick).unwrap_or_else(|| panic!("{f}"));
                for line in f[from..to].lines().skip(1) {
                    assert!(
                        line.starts_with("\tmov"),
                        "{name}, {target:?}: {line:?} between the compare and the pick:\n{f}"
                    );
                }
            }
        }
    }
}

/// The `(slot, register)` of each load of a spill slot directly followed by
/// a store of the same register back into it.
fn slot_round_trips(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .windows(2)
        .filter_map(|pair| {
            let (slot, register) = move_operands(pair[0])?;
            let (stored, back) = move_operands(pair[1])?;
            (slot.contains("(%r")
                && register.starts_with('%')
                && stored == register
                && back == slot)
                .then(|| format!("{slot} through {register}"))
        })
        .collect()
}

/// The source and destination of a `mov*` line of an assembly listing.
fn move_operands(line: &str) -> Option<(&str, &str)> {
    let (op, operands) = line.trim().split_once('\t')?;
    let (src, dst) = operands.split_once(", ")?;
    op.starts_with("mov").then_some((src, dst))
}

#[test]
fn a_copy_within_one_spill_slot_emits_nothing() {
    // Review of stage 4, observation 2: a copy between two values that
    // coalescing joined, made while their slot holds them, loaded the slot
    // and stored it back. With every value spilled, every coalesced copy
    // is one: the two-address forms' copies, block arguments, results.
    let loop_ir = "
function @g(i64, f64) -> f64 external {
block0(v0: i64, v1: f64):
    v2 = iconst.i64 0
    jump block1(v2, v1)
block1(v3: i64, v4: f64):
    v5 = iadd.i64 v3, v0
    v6 = fmul.f64 v4, v1
    v7 = icmp.i64 slt v5, v0
    brif v7, block1(v5, v6), block2
block2:
    return v6
}";
    for (form, function) in FORMS.iter().copied().chain([("loop", loop_ir)]) {
        let ir = format!("abi lowered{function}\n");
        for target in [Target::LinuxGnu, Target::WindowsGnu] {
            let text = spilled(&ir, target);
            let trips = slot_round_trips(&text);
            assert!(trips.is_empty(), "{form}, {target:?}: {trips:?}\n{text}");
        }
    }
}

/// Checks the program `v0 = %rdi; v1 = v0; %rax = v1; return %rax` against
/// a rewrite that keeps `v0` and `v1` in spill slot 0 and leaves their copy
/// as the placeholder `Store` of the slot to itself, after `mutate` changed
/// the program, the rewrite and its origins.
fn check_slot_copy(
    mutate: impl FnOnce(&mut Vec<MInst>, &mut Vec<MInst>, &mut Vec<u32>),
) -> Result<(), Box<CheckError>> {
    let arena = Bump::new();
    let mut func = MFunction::new_in(&arena);
    let block = func.block(&arena);
    let [first, second] = [func.vreg(), func.vreg()];
    let copy = |dst: Reg, src: Reg| MInst::Mov {
        width: Width::B64,
        dst,
        src: Operand::Reg(src),
    };
    let (v0, v1) = (Reg::Virt(first), Reg::Virt(second));
    let rax = Reg::Phys(PReg::Rax);
    let ret = MInst::Ret {
        uses: PRegSet::of(&[PReg::Rax]),
    };
    let mut original = vec![
        copy(v0, Reg::Phys(PReg::Rdi)),
        copy(v1, v0),
        copy(rax, v1),
        ret,
    ];
    let slot = Mem::new(Base::Frame(FrameObject::Spill(0)), 0);
    let mut rewritten = vec![
        MInst::Store {
            width: Width::B64,
            dst:   slot,
            src:   Operand::Reg(Reg::Phys(PReg::Rdi)),
        },
        MInst::Store {
            width: Width::B64,
            dst:   slot,
            src:   Operand::Mem(slot),
        },
        MInst::Mov {
            width: Width::B64,
            dst:   rax,
            src:   Operand::Mem(slot),
        },
        ret,
    ];
    let mut origins = vec![0, 1, 2, 3];
    mutate(&mut original, &mut rewritten, &mut origins);
    func.blocks[block.index()].insts.extend(rewritten);
    check(&func, &[&original[..]], &[&origins[..]], &arena)
        .map(drop)
        .map_err(|error| Box::new(*error))
}

#[test]
fn the_checker_accepts_a_copy_within_one_spill_slot() {
    check_slot_copy(|_, _, _| {}).unwrap();
}

#[test]
fn the_checker_rejects_a_copy_within_the_wrong_spill_slot() {
    let slot = |slot: u32| Mem::new(Base::Frame(FrameObject::Spill(slot)), 0);
    // The placeholder names a slot that does not hold the source.
    let error = check_slot_copy(|_, rewritten, _| {
        rewritten[1] = MInst::Store {
            width: Width::B64,
            dst:   slot(1),
            src:   Operand::Mem(slot(1)),
        };
    })
    .expect_err("slot 1 does not hold v0");
    assert!(
        matches!(
            error.kind,
            ErrorKind::Missing {
                loc: Loc::Spill(1),
                ..
            }
        ),
        "{error}"
    );
    // A copy between two slots is not an x86 instruction.
    let error = check_slot_copy(|_, rewritten, _| {
        rewritten[1] = MInst::Store {
            width: Width::B64,
            dst:   slot(1),
            src:   Operand::Mem(slot(0)),
        };
    })
    .expect_err("a memory-to-memory move");
    assert!(matches!(error.kind, ErrorKind::Shape), "{error}");
    // The copy cannot simply be left out: every program instruction has
    // its rewritten form.
    let error = check_slot_copy(|_, rewritten, origins| {
        let _placeholder = rewritten.remove(1);
        *origins = vec![0, 2, 3];
    })
    .expect_err("the copy is missing");
    assert!(matches!(error.kind, ErrorKind::Order), "{error}");
}

#[test]
fn the_checker_rejects_a_function_of_other_blocks() {
    let arena = Bump::new();
    let mut func = MFunction::new_in(&arena);
    let _block = func.block(&arena);
    let error = check(&func, &[], &[], &arena).expect_err("one block against none");
    assert!(matches!(error.kind, ErrorKind::Blocks), "{error}");
}

/// A landing pad starts from the state right after its guarded call, not
/// from the end of the block: a move between the call and the `Try` that
/// the pad's value depends on reaches the normal successor only.
#[test]
fn the_checker_starts_a_pad_from_the_state_after_its_call() {
    use crate::backend::native::mir::Callee;
    let arena = Bump::new();
    let mut func = MFunction::new_in(&arena);
    let entry = func.block(&arena);
    let normal = func.block(&arena);
    let unwind = func.block(&arena);
    let v = func.vreg();
    let phys = Reg::Phys;
    let mov = |dst, src| MInst::Mov {
        width: Width::B64,
        dst,
        src: Operand::Reg(src),
    };
    let call = MInst::Call {
        callee:        Callee::Reg(phys(PReg::Rdi)),
        uses:          PRegSet::EMPTY,
        clobbers:      PRegSet::EMPTY,
        returns_twice: false,
        guarded:       true,
    };
    let finish = MInst::Try { normal, unwind };
    let ret = MInst::Ret {
        uses: PRegSet::EMPTY,
    };
    // v0 is defined in %rbx, moved to %r12, and read from %r12 in the pad.
    let define = mov(phys(PReg::Rbx), phys(PReg::Rdi));
    let transport = mov(phys(PReg::R12), phys(PReg::Rbx));
    let use_value = mov(phys(PReg::Rax), phys(PReg::R12));
    let original_entry = [mov(Reg::Virt(v), phys(PReg::Rdi)), call, finish];
    let original_unwind = [mov(phys(PReg::Rax), Reg::Virt(v)), ret];
    let original: &[&[MInst]] = &[&original_entry, &[ret], &original_unwind];
    func.blocks[normal.index()].insts.push(ret);
    func.blocks[unwind.index()].insts.extend([use_value, ret]);
    func.blocks[entry.index()]
        .insts
        .extend([define, transport, call, finish]);
    _ = check(
        &func,
        original,
        &[&[0, INSERTED, 1, 2], &[0], &[0, 1]],
        &arena,
    )
    .expect("the move precedes the call");
    // With the move after the call, the normal edge still finds v0 in
    // %r12, but the pad does not.
    func.blocks[entry.index()].insts.clear();
    func.blocks[entry.index()]
        .insts
        .extend([define, call, transport, finish]);
    let error = check(
        &func,
        original,
        &[&[0, 1, INSERTED, 2], &[0], &[0, 1]],
        &arena,
    )
    .expect_err("the unwind edge bypasses the move");
    assert_eq!(error.block, unwind);
    assert!(
        matches!(
            error.kind,
            ErrorKind::Missing {
                value: Value::Virt(found),
                loc:   Loc::Reg(PReg::R12),
            } if found == v
        ),
        "{error}"
    );
}

/// A program instruction other than a copy may write a virtual register
/// only to a register of its class (`placed`).
#[test]
fn the_checker_rejects_an_instruction_writing_a_register_of_the_wrong_class() {
    let arena = Bump::new();
    let mut func = MFunction::new_in(&arena);
    let entry = func.block(&arena);
    let v = func.vreg();
    let write = |dst| MInst::Mov {
        width: Width::B64,
        dst,
        src: Operand::Imm(3),
    };
    let ret = MInst::Ret {
        uses: PRegSet::EMPTY,
    };
    let original = [write(Reg::Virt(v)), ret];
    func.blocks[entry.index()]
        .insts
        .extend([write(Reg::Phys(PReg::Xmm9)), ret]);
    let error = check(&func, &[&original], &[&[0, 1]], &arena).expect_err("an SSE register");
    assert_eq!(error.kind, ErrorKind::Shape, "{error}");
}

/// A program instruction must stay itself with its registers replaced: a
/// rewrite that changes anything else is rejected.
#[test]
fn the_checker_rejects_an_instruction_changed_beyond_its_registers() {
    let arena = Bump::new();
    let mut func = MFunction::new_in(&arena);
    let entry = func.block(&arena);
    let v = func.vreg();
    let write = |dst, value| MInst::Mov {
        width: Width::B64,
        dst,
        src: Operand::Imm(value),
    };
    let ret = MInst::Ret {
        uses: PRegSet::EMPTY,
    };
    let original = [write(Reg::Virt(v), 3), ret];
    func.blocks[entry.index()]
        .insts
        .extend([write(Reg::Phys(PReg::Rax), 4), ret]);
    let error = check(&func, &[&original], &[&[0, 1]], &arena).expect_err("another constant");
    assert_eq!(error.kind, ErrorKind::Shape, "{error}");
}

#[test]
fn the_checker_rejects_a_slot_overwritten_while_a_copy_of_it_lives() {
    // The program sets v0 again before reading v1. Both live in slot 0, so
    // the new v0 overwrites the v1 the slot held: the slot cannot hold the
    // two values at once.
    let error = check_slot_copy(|original, rewritten, origins| {
        original.insert(
            2,
            MInst::Mov {
                width: Width::B64,
                dst:   Reg::Virt(VReg::new(0)),
                src:   Operand::Reg(Reg::Phys(PReg::Rsi)),
            },
        );
        rewritten.insert(
            2,
            MInst::Store {
                width: Width::B64,
                dst:   Mem::new(Base::Frame(FrameObject::Spill(0)), 0),
                src:   Operand::Reg(Reg::Phys(PReg::Rsi)),
            },
        );
        *origins = vec![0, 1, 2, 3, 4];
    })
    .expect_err("v1 was overwritten");
    assert!(
        matches!(
            error.kind,
            ErrorKind::Missing {
                value: Value::Virt(_),
                loc:   Loc::Spill(0),
            }
        ),
        "{error}"
    );
}

/// A function that loads twenty values at a time from its parameter and
/// sums them, `phases` times in a row, adding each phase's sum to the
/// next: only that sum is live from one phase into the next. With
/// `setjmp`, it calls `@_setjmp` first.
fn pressure_phases(phases: usize, setjmp: bool) -> String {
    let mut ir =
        String::from("abi lowered\nfunction @_setjmp(ptr) -> i32 external returns_twice\n");
    ir.push_str("function @f(ptr) -> i64 external {\nblock0(v0: ptr):\n");
    let mut next = 1;
    let mut value = || {
        next += 1;
        next - 1
    };
    if setjmp {
        let result = value();
        writeln!(ir, "    v{result} = call @_setjmp(v0)").unwrap();
    }
    let mut carried = None;
    for phase in 0..phases {
        let mut loaded = Vec::new();
        for index in 0..20 {
            let (offset, address, load) = (value(), value(), value());
            writeln!(
                ir,
                "    v{offset} = iconst.i64 {}\n    v{address} = ptr_add v0, v{offset}\n    \
                 v{load} = load.i64 v{address}, align 8",
                8 * (20 * phase + index),
            )
            .unwrap();
            loaded.push(load);
        }
        let mut sum = carried.unwrap_or(loaded[0]);
        for &load in &loaded[usize::from(carried.is_none())..] {
            let total = value();
            writeln!(ir, "    v{total} = iadd.i64 v{sum}, v{load}").unwrap();
            sum = total;
        }
        carried = Some(sum);
    }
    writeln!(ir, "    return v{}\n}}", carried.unwrap()).unwrap();
    ir
}

/// The spill slot of each spilled representative register.
fn spill_slots(func: &MFunction<'_>, allocation: &Allocation<'_>) -> Vec<(u32, VReg)> {
    let mut slots = Vec::new();
    for index in 0..func.vreg_count() {
        let vreg = VReg::new(index);
        if allocation.representative(vreg) != vreg {
            continue;
        }
        let mut spilled = allocation
            .locations(vreg)
            .filter_map(|location| match location {
                | Location::Spill(slot) => Some(slot),
                | _ => None,
            });
        if let Some(slot) = spilled.next() {
            assert!(
                spilled.all(|other| other == slot),
                "a register keeps one spill slot"
            );
            slots.push((slot, vreg));
        }
    }
    slots
}

#[test]
fn registers_spilled_in_disjoint_phases_share_slots() {
    let one = pressure_phases(1, false);
    let three = pressure_phases(3, false);
    let single = with_allocation(&one, "f", Target::LinuxGnu, |_, func, allocation| {
        let spilled = spill_slots(func, allocation);
        assert!(!spilled.is_empty(), "{one}");
        allocation.spill_slots
    });
    with_allocation(&three, "f", Target::LinuxGnu, |_, func, allocation| {
        let spilled = spill_slots(func, allocation);
        let slots = u32::try_from(spilled.len()).unwrap();
        // Every phase spills about as much as the first, but the later ones
        // take the slots of the phases before them: the frame grows by the
        // carried sum at most, not by a phase's worth of slots each time.
        assert!(slots > allocation.spill_slots, "{three}");
        assert!(
            allocation.spill_slots <= single + 2,
            "{} slots for {single}",
            allocation.spill_slots
        );
    });
    // The rewrite runs the allocation checker in debug builds, which
    // proves that no register reads a slot another one overwrote.
    _ = check_corrupted(&three, "f", Target::LinuxGnu, |_, _| {}).unwrap();
}

#[test]
fn registers_spilled_at_once_keep_their_own_slots() {
    // Within one phase, every spilled load is live until the sum reads it,
    // while the others are.
    let ir = pressure_phases(1, false);
    with_allocation(&ir, "f", Target::LinuxGnu, |_, func, allocation| {
        let spilled = spill_slots(func, allocation);
        assert!(spilled.len() > 1, "{ir}");
        let mut slots: Vec<u32> = spilled.iter().map(|&(slot, _)| slot).collect();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(
            slots.len(),
            spilled.len(),
            "overlapping spills share no slot: {spilled:?}"
        );
        assert_eq!(allocation.spill_slots, u32::try_from(slots.len()).unwrap());
    });
}

#[test]
fn functions_that_call_setjmp_share_no_spill_slot() {
    // A value live across `setjmp` but dead on the path to the `longjmp`
    // that returns there must keep its slot over that path, which the
    // allocator cannot see; such a function gives every register its own.
    let ir = pressure_phases(3, true);
    with_allocation(&ir, "f", Target::LinuxGnu, |_, func, allocation| {
        let spilled = spill_slots(func, allocation);
        assert_eq!(
            allocation.spill_slots,
            u32::try_from(spilled.len()).unwrap(),
            "{ir}"
        );
    });
}

/// A module that fixes the five registers a call preserves in both
/// conventions (GNU global register variables): twenty values live across
/// calls, with reads and writes of the fixed registers between them.
fn pressure_with_fixed_registers() -> String {
    let mut ir = String::from(
        "abi lowered
fixed registers rbx, r12, r13, r14, r15

function @g(i64) -> i64 external
function @f(ptr) -> i64 external {
block0(v0: ptr):
",
    );
    for index in 0..20 {
        writeln!(
            ir,
            "    v{} = iconst.i64 {}\n    v{} = ptr_add v0, v{}\n    v{} = load.i64 v{}, align 8",
            3 * index + 1,
            8 * index,
            3 * index + 2,
            3 * index + 1,
            3 * index + 3,
            3 * index + 2,
        )
        .unwrap();
    }
    ir.push_str(
        "    v61 = intrinsic x86.read_register 3
    v62 = call @g(v61)
    intrinsic x86.write_register 12, v62
    v63 = intrinsic x86.read_register 15
    v64 = call @g(v63)
    intrinsic x86.write_register 3, v64
",
    );
    let mut sum = 64;
    for (next, index) in (65..).zip(0..20) {
        writeln!(ir, "    v{next} = iadd.i64 v{sum}, v{}", 3 * index + 3).unwrap();
        sum = next;
    }
    writeln!(ir, "    return v{sum}\n}}").unwrap();
    ir
}

/// No value is allocated a register the module fixes, under either
/// convention and under pressure, the prologue saves none of them, and the
/// checker accepts the allocation. GNU extension: GCC manual, "Global
/// Register Variables".
#[test]
fn fixed_registers_are_out_of_the_allocator_s_pools() {
    let ir = pressure_with_fixed_registers();
    let fixed = PRegSet::of(&[PReg::Rbx, PReg::R12, PReg::R13, PReg::R14, PReg::R15]);
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        with_allocation(&ir, "f", target, |_, func, allocation| {
            assert_eq!(func.fixed, fixed, "{target:?}");
            assert!(allocation.spill_slots > 0, "{target:?}: values spill");
            for index in 0..func.vreg_count() {
                for location in allocation.locations(VReg::new(index)) {
                    assert!(
                        !matches!(location, Location::Reg(register) if fixed.contains(register)),
                        "{target:?}: v{index} lives in {location:?}"
                    );
                }
            }
        });
        _ = check_corrupted(&ir, "f", target, |_, _| {}).unwrap();
        let text = assembly(&ir, target);
        let f = function_text(&text, "f");
        for register in ["%rbx", "%r12", "%r13", "%r14", "%r15"] {
            assert!(
                !f.contains(&format!("pushq\t{register}"))
                    && !f.contains(&format!("popq\t{register}")),
                "{target:?}: {register} is saved:\n{f}"
            );
        }
        // The accesses are plain copies from and to the registers.
        assert!(f.contains("movq\t%rbx, "), "{target:?}:\n{f}");
        assert!(f.contains(", %r12\n"), "{target:?}:\n{f}");
    }
}

/// A register the generated code needs for itself cannot be fixed: the
/// module is refused whole.
#[test]
fn a_register_the_code_needs_cannot_be_fixed() {
    let ir = "abi lowered
fixed registers rax

function @f() -> i64 external {
block0:
    v0 = intrinsic x86.read_register 0
    return v0
}
";
    let arena = Bump::new();
    let module = crate::ir::parse_module(&arena, ir).unwrap();
    let mut text = String::new();
    let error = crate::backend::native::emit_assembly(&module, Target::LinuxGnu, &mut text)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("a global register variable in %rax, which the generated code needs"),
        "{error}"
    );
}

/// The allocation checker knows each function's spill scratch registers: a
/// function whose inline assembly fixes an operand in `%r10` has given that
/// register and `%r11` up, so a virtual register placed in either, or an
/// inserted reload into either, is rejected there and accepted where they
/// are the scratch registers. So is a global register variable's register.
#[test]
fn the_checker_rejects_registers_the_function_reserves() {
    let arena = Bump::new();
    let check_with = |scratch: [PReg; 2], fixed: PRegSet, register: PReg, inserted: bool| {
        let mut func = MFunction::new_in(&arena);
        func.scratch = scratch;
        func.fixed = fixed;
        let entry = func.block(&arena);
        let v = func.vreg();
        let ret = MInst::Ret {
            uses: PRegSet::of(&[PReg::Rax]),
        };
        let write = |dst| MInst::Mov {
            width: Width::B64,
            dst,
            src: Operand::Imm(3),
        };
        let copy = |dst, src| MInst::Mov {
            width: Width::B64,
            dst,
            src: Operand::Reg(src),
        };
        let original = [
            write(Reg::Virt(v)),
            copy(Reg::Phys(PReg::Rax), Reg::Virt(v)),
            ret,
        ];
        let (rewritten, origins): (&[MInst], &[u32]) = if inserted {
            // The value is computed in `%rcx` and moved by the allocator.
            (
                arena.alloc_slice_copy(&[
                    write(Reg::Phys(PReg::Rcx)),
                    copy(Reg::Phys(register), Reg::Phys(PReg::Rcx)),
                    copy(Reg::Phys(PReg::Rax), Reg::Phys(register)),
                    ret,
                ]),
                &[0, INSERTED, 1, 2],
            )
        } else {
            (
                arena.alloc_slice_copy(&[
                    write(Reg::Phys(register)),
                    copy(Reg::Phys(PReg::Rax), Reg::Phys(register)),
                    ret,
                ]),
                &[0, 1, 2],
            )
        };
        func.blocks[entry.index()]
            .insts
            .extend_from_slice(rewritten);
        check(&func, &[&original], &[origins], &arena).map(|_| ())
    };
    let moved = [PReg::R15, PReg::R14];
    for register in [PReg::R10, PReg::R11] {
        for inserted in [false, true] {
            check_with(conv::SCRATCH, PRegSet::EMPTY, register, inserted)
                .unwrap_or_else(|error| panic!("{register:?}: {error}"));
            let error = check_with(moved, PRegSet::EMPTY, register, inserted)
                .expect_err("a register the function gave up");
            assert_eq!(error.kind, ErrorKind::Reserved(register), "{error}");
        }
    }
    for inserted in [false, true] {
        check_with(moved, PRegSet::EMPTY, PReg::R15, inserted)
            .unwrap_or_else(|error| panic!("{error}"));
        let error = check_with(
            conv::SCRATCH,
            PRegSet::of(&[PReg::R12]),
            PReg::R12,
            inserted,
        )
        .expect_err("a global register variable's register");
        assert_eq!(error.kind, ErrorKind::Reserved(PReg::R12), "{error}");
    }
}
