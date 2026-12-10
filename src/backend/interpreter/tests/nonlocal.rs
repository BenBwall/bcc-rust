//! Non-local jumps: `setjmp` returning again through `longjmp` from deeper
//! frames, the value 0 delivered as 1, buffers whose frame has returned,
//! MinGW-w64's `mingw_getsp`, corrupted buffers, dynamic objects across a
//! jump, the accepted `setjmp` shapes, returns-twice functions without
//! a model, GCC's `__builtin_setjmp` and `__builtin_longjmp`, and GCC's
//! untyped calls (`apply_args`, `apply`, `apply_return`).
//! C99: §7.13.2.1 paragraphs 2-4, p. 244; PDF p. 256.

use super::*;

/// `@main` saves into a stack buffer, calls `@thrower` (two frames deep)
/// with `VALUE`, and returns what the second `setjmp` return gave plus the
/// number of times the first branch ran, read from a slot through
/// volatile accesses, as C requires of a local changed between the two
/// (C99 §7.13.2.1p3).
const THROW: &str = "\
function @setjmp(ptr) -> i32 external
function @longjmp(ptr, i32) external

function @thrower(ptr, i32) internal {
block0(v0: ptr, v1: i32):
    call @longjmp(v0, v1)
    unreachable
}

function @middle(ptr, i32) -> i32 internal {
    slot0 = stack_slot 16, align 8
block0(v0: ptr, v1: i32):
    call @thrower(v0, v1)
    v2 = iconst.i32 100
    return v2
}

function @main() -> i32 external {
    slot0 = stack_slot 200, align 8
    slot1 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = stack_addr slot1
    v2 = iconst.i32 0
    store.i32 v2, v1, align 4
    v3 = call @setjmp(v0)
    v4 = icmp.i32 eq v3, v2
    brif v4, block1, block2
block1:
    v5 = load.i32 volatile v1, align 4
    v6 = iconst.i32 1
    v7 = iadd.i32 v5, v6
    store.i32 volatile v7, v1, align 4
    v8 = iconst.i32 VALUE
    v9 = call @middle(v0, v8)
    return v9
block2:
    v10 = load.i32 volatile v1, align 4
    v11 = iadd.i32 v3, v10
    return v11
}
";

#[test]
fn longjmp_returns_from_setjmp_again_with_its_value() {
    assert_eq!(returned(&THROW.replace("VALUE", "9"), "main"), int(10));
    // C99 §7.13.2.1p4: setjmp cannot return 0 through longjmp.
    assert_eq!(returned(&THROW.replace("VALUE", "0"), "main"), int(2));
}

#[test]
fn longjmp_to_a_returned_frame_is_undefined() {
    let text = "\
function @setjmp(ptr) -> i32 external
function @longjmp(ptr, i32) external

function @save(ptr) -> i32 internal {
block0(v0: ptr):
    v1 = call @setjmp(v0)
    return v1
}

function @main() -> i32 external {
    slot0 = stack_slot 200, align 8
block0:
    v0 = stack_addr slot0
    v1 = call @save(v0)
    v2 = iconst.i32 1
    call @longjmp(v0, v2)
    return v1
}
";
    assert_eq!(undefined(text, "main"), UbKind::InvalidJmpBuf);
    // A buffer no setjmp filled holds poison.
    let unfilled = text.replace("v1 = call @save(v0)", "v1 = iconst.i32 0");
    assert_eq!(undefined(&unfilled, "main"), UbKind::InvalidJmpBuf);
}

#[test]
fn mingw_setjmp_takes_the_stack_pointer() {
    // MinGW-w64's non-Clang `setjmp(b)` is `_setjmp(b, mingw_getsp())`.
    let text = "\
function @mingw_getsp() -> ptr external
function @_setjmp(ptr, ptr) -> i32 external returns_twice
function @longjmp(ptr, i32) external

function @main() -> i32 external {
    slot0 = stack_slot 256, align 16
block0:
    v0 = stack_addr slot0
    v1 = call @mingw_getsp()
    v2 = call @_setjmp(v0, v1)
    v3 = iconst.i32 0
    v4 = icmp.i32 eq v2, v3
    brif v4, block1, block2
block1:
    v5 = iconst.i32 6
    call @longjmp(v0, v5)
    unreachable
block2:
    return v2
}
";
    assert_eq!(returned(text, "main"), int(6));
}

#[test]
fn other_returns_twice_functions_are_unsupported() {
    for declaration in [
        "function @vfork() -> i32 external",
        "function @vfork() -> i32 external returns_twice",
        "function @save_context() -> i32 external returns_twice",
    ] {
        let name = if declaration.contains("vfork") {
            "vfork"
        } else {
            "save_context"
        };
        let text = format!(
            "{declaration}\nfunction @main() -> i32 external {{\nblock0:\n    v0 = call \
             @{name}()\n    return v0\n}}\n"
        );
        match run_text(&text, "main").result {
            | Err(Trap::Unsupported(trap::Unsupported::ReturnsTwice, _)) => {},
            | other => panic!("{declaration}: {other:?}"),
        }
    }
}

#[test]
fn environment_functions_check_their_signatures() {
    for (declaration, call) in [
        (
            "function @setjmp(ptr) -> i64 external",
            "v1 = call @setjmp(v0)",
        ),
        (
            "function @setjmp(i64) -> i32 external",
            "v1 = call @setjmp(v2)",
        ),
        (
            "function @longjmp(ptr) external",
            "call @longjmp(v0)\n    v1 = iconst.i32 0",
        ),
    ] {
        let text = format!(
            "{declaration}\nfunction @main() -> i32 external {{\n    slot0 = stack_slot 200, \
             align 8\nblock0:\n    v0 = stack_addr slot0\n    v2 = iconst.i64 0\n    {call}\n    \
             v3 = iconst.i32 0\n    return v3\n}}\n"
        );
        assert_eq!(
            undefined(&text, "main"),
            UbKind::SignatureMismatch,
            "{declaration}"
        );
    }
}

#[test]
fn a_corrupted_resume_block_traps_instead_of_panicking() {
    // Word 2 of the record is the resume block; u64::MAX names no block.
    let text = "\
function @setjmp(ptr) -> i32 external
function @longjmp(ptr, i32) external

function @main() -> i32 external {
    slot0 = stack_slot 200, align 8
block0:
    v0 = stack_addr slot0
    v1 = call @setjmp(v0)
    v2 = iconst.i32 0
    v3 = icmp.i32 eq v1, v2
    brif v3, block1, block2
block1:
    v4 = iconst.i64 16
    v5 = ptr_add v0, v4
    v6 = iconst.i64 -1
    store.i64 v6, v5, align 8
    v7 = iconst.i32 1
    call @longjmp(v0, v7)
    unreachable
block2:
    return v1
}
";
    assert_eq!(undefined(text, "main"), UbKind::InvalidJmpBuf);
}

/// `@main(mode)` allocates one dynamic object before its `setjmp` and one
/// after it, and `@deep` allocates its own before jumping back. Mode 0
/// reads the first, which the jump keeps; modes 1 and 2 read the other two,
/// which the jump releases with the stack they lived on.
/// C99: §7.13.2.1 paragraph 2, p. 244; PDF p. 256.
const DYNAMIC: &str = "\
function @setjmp(ptr) -> i32 external
function @longjmp(ptr, i32) external

function @deep(ptr, ptr) internal {
block0(v0: ptr, v1: ptr):
    v2 = iconst.i64 4
    v3 = dyn_alloca.i64 v2, align 4
    v4 = iconst.i32 9
    store.i32 v4, v3, align 4
    store.ptr v3, v1, align 8
    v5 = iconst.i32 1
    call @longjmp(v0, v5)
    unreachable
}

function @main(i32) -> i32 external {
    slot0 = stack_slot 200, align 8
    slot1 = stack_slot 8, align 8
    slot2 = stack_slot 8, align 8
block0(v0: i32):
    v1 = stack_addr slot0
    v2 = stack_addr slot1
    v3 = stack_addr slot2
    v4 = iconst.i64 4
    v5 = dyn_alloca.i64 v4, align 4
    v6 = iconst.i32 7
    store.i32 v6, v5, align 4
    v7 = call @setjmp(v1)
    v8 = iconst.i32 0
    v9 = icmp.i32 eq v7, v8
    brif v9, block1, block2
block1:
    v10 = dyn_alloca.i64 v4, align 4
    store.i32 v6, v10, align 4
    store.ptr volatile v10, v2, align 8
    call @deep(v1, v3)
    unreachable
block2:
    v11 = iconst.i32 1
    v12 = icmp.i32 eq v0, v11
    brif v12, block3, block4
block3:
    v13 = load.ptr volatile v2, align 8
    v14 = load.i32 v13, align 4
    return v14
block4:
    v15 = iconst.i32 2
    v16 = icmp.i32 eq v0, v15
    brif v16, block5, block6
block5:
    v17 = load.ptr volatile v3, align 8
    v18 = load.i32 v17, align 4
    return v18
block6:
    v19 = load.i32 v5, align 4
    return v19
}
";

#[test]
fn longjmp_keeps_older_dynamic_objects_and_releases_newer_ones() {
    assert_eq!(returned_with(DYNAMIC, "main", &[int(0)]), int(7));
    for mode in [1, 2] {
        match run_text_with(DYNAMIC, "main", &[int(mode)], Limits::default()).result {
            | Err(Trap::UndefinedBehavior(UbKind::DanglingPointer, _)) => {},
            | other => panic!("mode {mode}: {other:?}"),
        }
    }
}

#[test]
fn setjmp_accepts_the_three_x86_64_library_shapes_only() {
    let program = |params: &str, args: &str| {
        format!(
            "function @sigsetjmp({params}) -> i32 external\nfunction @main() -> i32 external {{\n    \
             slot0 = stack_slot 200, align 8\nblock0:\n    v0 = stack_addr slot0\n    v1 = \
             iconst.i32 1\n    v2 = iconst.i64 1\n    v3 = call @sigsetjmp({args})\n    return \
             v3\n}}\n"
        )
    };
    // glibc's buffer alone, `sigsetjmp`'s mask flag, MinGW-w64's frame.
    for (params, args) in [
        ("ptr", "v0"),
        ("ptr, i32", "v0, v1"),
        ("ptr, ptr", "v0, v0"),
    ] {
        assert_eq!(returned(&program(params, args), "main"), int(0), "{params}");
    }
    for (params, args) in [
        ("ptr, i64", "v0, v2"),
        ("ptr, ptr, ptr", "v0, v0, v0"),
        ("ptr, i32, ...", "v0, v1, v1"),
    ] {
        assert_eq!(
            undefined(&program(params, args), "main"),
            UbKind::SignatureMismatch,
            "{params}"
        );
    }
}

/// `@main` fills a five-word buffer as `__builtin_setjmp` does, calls
/// `@thrower`, which jumps back with `sjlj_longjmp`, and returns ten times
/// the second result plus the count kept in a volatile slot, then the
/// buffer's frame address word compared with its own frame address.
/// GNU extension: GCC manual, "Nonlocal Gotos".
const BUILTIN: &str = "\
function @thrower(ptr) internal {
block0(v0: ptr):
    sjlj_longjmp v0
    unreachable
}

function @main() -> i32 external {
    slot0 = stack_slot 40, align 8
    slot1 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = stack_addr slot1
    v2 = iconst.i32 0
    store.i32 v2, v1, align 4
    v3 = frame_address
    store.ptr v3, v0, align 8
    v4 = stack_save
    v5 = iconst.i64 16
    v6 = ptr_add inbounds v0, v5
    store.ptr v4, v6, align 8
    v7 = sjlj_setjmp v0
    v8 = icmp.i32 eq v7, v2
    brif v8, block1, block2
block1:
    v9 = load.i32 volatile v1, align 4
    v10 = iconst.i32 1
    v11 = iadd.i32 v9, v10
    store.i32 volatile v11, v1, align 4
    call @thrower(v0)
    unreachable
block2:
    v12 = load.i32 volatile v1, align 4
    v13 = iconst.i32 10
    v14 = imul.i32 v7, v13
    v15 = iadd.i32 v14, v12
    v16 = load.ptr v0, align 8
    v17 = frame_address
    v18 = icmp.ptr eq v16, v17
    v19 = zext.i32 v18
    v20 = imul.i32 v19, v13
    v21 = imul.i32 v20, v13
    v22 = iadd.i32 v15, v21
    return v22
}
";

#[test]
fn builtin_longjmp_resumes_builtin_setjmp_with_one() {
    // 10 * 1 + 1 round, and the frame address word left in place (100).
    assert_eq!(returned(BUILTIN, "main"), int(111));
}

#[test]
fn builtin_longjmp_needs_a_live_builtin_setjmp() {
    // The saving frame has returned.
    let returned_frame = "\
function @save(ptr) -> i32 internal {
block0(v0: ptr):
    v1 = sjlj_setjmp v0
    return v1
}

function @main() -> i32 external {
    slot0 = stack_slot 40, align 8
block0:
    v0 = stack_addr slot0
    v1 = call @save(v0)
    sjlj_longjmp v0
    unreachable
}
";
    assert_eq!(undefined(returned_frame, "main"), UbKind::InvalidJmpBuf);
    // A buffer no `sjlj_setjmp` filled holds poison.
    let unfilled = returned_frame.replace("v1 = call @save(v0)", "v1 = iconst.i32 0");
    assert_eq!(undefined(&unfilled, "main"), UbKind::InvalidJmpBuf);
    // A library `setjmp` record does not resume through `sjlj_longjmp`,
    // nor the other way round.
    let library = BUILTIN
        .replace("v7 = sjlj_setjmp v0", "v7 = call @setjmp(v0)")
        .replace(
            "    slot0 = stack_slot 40, align 8",
            "    slot0 = stack_slot 200, align 8",
        );
    let library = format!("function @setjmp(ptr) -> i32 external\n{library}");
    assert_eq!(undefined(&library, "main"), UbKind::InvalidJmpBuf);
    let builtin = THROW.replace("v3 = call @setjmp(v0)", "v3 = sjlj_setjmp v0");
    assert_eq!(
        undefined(&builtin.replace("VALUE", "1"), "main"),
        UbKind::InvalidJmpBuf
    );
}

/// GCC's untyped calls in a module lowered for System V: `@forward` hands
/// its registers and its one stack argument on to `@callee`, which reads
/// them as its own signature places them, and returns what that returns;
/// `@swapped` names the same registers in another parameter order, so the
/// values arrive by register, not by position. Both `apply_args` of one
/// activation are one block.
/// GNU extension: GCC manual, "Constructing Calls".
const APPLY: &str = "\
target triple = \"x86_64-unknown-linux-gnu\"
abi lowered

function @callee(i64, f64, i64, i64, i64, i64, i64, i64) -> i64 internal {
block0(v0: i64, v1: f64, v2: i64, v3: i64, v4: i64, v5: i64, v6: i64, v7: i64):
    v8 = fptosi.i64 v1
    v9 = iconst.i64 10
    v10 = imul.i64 v7, v9
    v11 = iadd.i64 v0, v10
    v12 = iadd.i64 v11, v8
    v13 = imul.i64 v6, v9
    v14 = imul.i64 v13, v9
    v15 = iadd.i64 v12, v14
    return v15
}

function @swapped(i64, i64, i64, i64, i64, i64, f64, i64) -> i64 internal {
block0(v0: i64, v1: i64, v2: i64, v3: i64, v4: i64, v5: i64, v6: f64, v7: i64):
    v8 = call @callee(v0, v6, v1, v2, v3, v4, v5, v7)
    return v8
}

function @forward(i64, f64, i64, i64, i64, i64, i64, i64) -> i64 internal {
block0(v0: i64, v1: f64, v2: i64, v3: i64, v4: i64, v5: i64, v6: i64, v7: i64):
    v8 = apply_args
    v9 = apply_args
    v10 = iconst.i64 8
    v11 = func_addr @TARGET
    v12 = apply v11, v8, v10
    v13 = icmp.ptr eq v8, v9
    brif v13, block1, block2
block1:
    apply_return v12
    unreachable
block2:
    v14 = iconst.i64 0
    return v14
}

function @relay(i64) -> i64 internal {
block0(v0: i64):
    v1 = apply_args
    v2 = iconst.i64 8
    v3 = func_addr @callee
    v4 = apply v3, v1, v2
    apply_return v4
    unreachable
}

function @relay_twice(i64) -> i64 internal {
block0(v0: i64):
    v1 = apply_args
    v2 = iconst.i64 8
    v3 = func_addr @relay
    v4 = apply v3, v1, v2
    apply_return v4
    unreachable
}

function @main() -> i64 external {
block0:
    v0 = iconst.i64 3
    v1 = fconst.f64 0x4014000000000000
    v2 = iconst.i64 0
    v3 = iconst.i64 9
    v4 = iconst.i64 7
    v5 = call @forward(v0, v1, v2, v2, v2, v2, v3, v4)
    return v5
}
";

#[test]
fn untyped_calls_forward_registers_and_stack_arguments() {
    // 3 in `%rdi`, 5.0 in `%xmm0`, 9 in `%r9` and 7 on the stack:
    // 3 + 5 + 100 * 9 + 10 * 7, whichever order the callee names them in.
    for target in ["callee", "swapped"] {
        let text = APPLY.replace("TARGET", target);
        assert_eq!(returned(&text, "main"), int(978), "{target}");
    }
}

/// A function entered through `apply` has the registers and the stack
/// arguments of the block it was called with, whatever its own signature
/// names, so its `apply_args` hands all of them on: `@relay` names one
/// parameter and forwards eight, and `@relay_twice` forwards to it.
#[test]
fn untyped_calls_forward_through_any_number_of_forwarders() {
    for target in ["relay", "relay_twice"] {
        let text = APPLY.replace("TARGET", target);
        assert_eq!(returned(&text, "main"), int(978), "{target}");
    }
}

#[test]
fn untyped_calls_need_a_system_v_post_abi_module() {
    let text = "function @main() -> i32 external {\nblock0:\n    v0 = apply_args\n    v1 = \
                iconst.i32 0\n    return v1\n}\n";
    match run_text(text, "main").result {
        | Err(Trap::Unsupported(trap::Unsupported::ApplyConvention, _)) => {},
        | other => panic!("{other:?}"),
    }
}
