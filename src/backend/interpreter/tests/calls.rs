//! Calls: indirect calls through function pointers, unknown functions, and
//! variadic arguments.

use super::*;

const ADD: &str = "\
function @add(i32, i32) -> i32 internal {
block0(v0: i32, v1: i32):
    v2 = iadd.i32 v0, v1
    return v2
}
";

#[test]
fn indirect_calls_go_through_function_addresses() {
    let text = format!(
        "global @handlers internal constant size 8, align 8 = bytes \"0000000000000000\" relocs \
         [0: @add]

{ADD}
function @f() -> i32 external {{
block0:
    v0 = func_addr @add
    v1 = iconst.i32 2
    v2 = iconst.i32 3
    v3 = call_indirect v0(v1, v2) : (i32, i32) -> i32
    v4 = global_addr @handlers
    v5 = load.ptr v4, align 8
    v6 = call_indirect v5(v3, v3) : (i32, i32) -> i32
    v7 = icmp.ptr eq v0, v5
    v8 = zext.i32 v7
    v9 = iadd.i32 v6, v8
    return v9
}}
"
    );
    assert_eq!(returned(&text, "f"), int(11));
}

#[test]
fn open_host_calls_accept_promoted_parameters_but_check_the_result() {
    let text = "function @putchar(...) -> i32 external
function @main() -> i32 external {
block0:
    v0 = func_addr @putchar
    v1 = iconst.i32 65
    v2 = call_indirect v0(v1) : (i32) -> i32
    return v2
}
";
    let run = run_text(text, "main");
    assert_eq!(run.output, "A");
    assert_eq!(
        run.result.unwrap().termination,
        Termination::Returned(Some(int(65)))
    );
    let invalid = text
        .replace(
            "call_indirect v0(v1) : (i32) -> i32",
            "call_indirect v0(v1) : (i32) -> i64",
        )
        .replace("return v2", "return v1");
    assert_eq!(undefined(&invalid, "main"), UbKind::SignatureMismatch);
}

#[test]
fn bad_indirect_calls_are_undefined() {
    let call = |callee: &str, signature: &str| {
        let text = format!(
            "{ADD}
function @f() -> i32 external {{
    slot0 = stack_slot 4, align 4
block0:
    v0 = {callee}
    v1 = iconst.i32 1
    v2 = call_indirect v0(v1, v1) : {signature}
    return v1
}}
"
        );
        undefined(&text, "f")
    };
    let signature = "(i32, i32) -> i32";
    assert_eq!(
        call("func_addr @add", "(i32, i32) -> i64"),
        UbKind::SignatureMismatch
    );
    assert_eq!(
        call("stack_addr slot0", signature),
        UbKind::CallThroughNonFunction
    );
    assert_eq!(
        call("poison.ptr", signature),
        UbKind::CallThroughNonFunction
    );
    assert_eq!(call("null", signature), UbKind::CallThroughNonFunction);
}

#[test]
fn calls_the_host_lacks_trap_with_the_callee() {
    let text = "\
function @mystery(i32) -> i32 external

function @f() -> i32 external {
block0:
    v0 = iconst.i32 1
    v1 = func_addr @mystery
    v2 = call_indirect v1(v0) : (i32) -> i32
    return v2
}
";
    let run = run_text(text, "f");
    assert!(
        matches!(run.result, Err(Trap::UnknownFunction(callee, _)) if callee.as_u32() == 0),
        "{:?}",
        run.result
    );
    assert_eq!(
        run.message.as_deref(),
        Some("call to @mystery, which has no definition (in @f at inst2)")
    );
}

/// `@sum(n, ...)` adds its `n` variadic `i32` arguments, reading them in
/// `@vsum` through a `va_list` it passes on, and `@first(...)` checks
/// `va_copy`.
const VARIADIC: &str = "\
function @vsum(ptr, i32) -> i32 internal {
block0(v0: ptr, v1: i32):
    v2 = iconst.i32 0
    jump block1(v1, v2)
block1(v3: i32, v4: i32):
    v5 = iconst.i32 0
    v6 = icmp.i32 eq v3, v5
    brif v6, block3, block2
block2:
    v7 = va_arg.i32 v0
    v8 = iadd.i32 v4, v7
    v9 = iconst.i32 1
    v10 = isub.i32 v3, v9
    jump block1(v10, v8)
block3:
    return v4
}

function @sum(i32, ...) -> i32 internal {
    slot0 = stack_slot 24, align 8
    slot1 = stack_slot 24, align 8
block0(v0: i32):
    v1 = stack_addr slot0
    va_start v1
    v2 = va_arg.i32 v1
    v3 = stack_addr slot1
    va_copy v3, v1
    va_end v1
    v4 = iconst.i32 1
    v5 = isub.i32 v0, v4
    v6 = call @vsum(v3, v5)
    va_end v3
    v7 = iadd.i32 v2, v6
    return v7
}
";

#[test]
fn varargs_walk_the_extra_arguments() {
    let text = format!(
        "{VARIADIC}
function @f() -> i32 external {{
block0:
    v0 = iconst.i32 3
    v1 = iconst.i32 10
    v2 = iconst.i32 20
    v3 = iconst.i32 30
    v4 = call @sum(v0, v1, v2, v3)
    v5 = iconst.i32 1
    v6 = call @sum(v5, v0)
    v7 = iadd.i32 v4, v6
    return v7
}}
"
    );
    assert_eq!(returned(&text, "f"), int(63));
}

#[test]
fn varargs_misuse_is_undefined() {
    let misuse = |args: &str, body: &str| {
        let text = format!(
            "function @g(i32, ...) -> i32 internal {{
    slot0 = stack_slot 8, align 8
block0(v0: i32):
    v1 = stack_addr slot0
    {body}
    return v0
}}

function @f() -> i32 external {{
block0:
    v0 = iconst.i32 1
    v1 = iconst.i64 2
    v2 = call @g({args})
    return v2
}}
"
        );
        undefined(&text, "f")
    };
    assert_eq!(
        misuse(
            "v0, v0",
            "va_start v1\n    v2 = va_arg.i32 v1\n    v3 = va_arg.i32 v1"
        ),
        UbKind::VaArgPastEnd
    );
    assert_eq!(
        misuse("v0, v1", "va_start v1\n    v2 = va_arg.i32 v1"),
        UbKind::VaArgTypeMismatch
    );
    assert_eq!(
        misuse(
            "v0, v0",
            "va_start v1\n    va_end v1\n    v2 = va_arg.i32 v1"
        ),
        UbKind::InvalidVaList
    );
    assert_eq!(
        misuse("v0", "v2 = va_arg.i32 v1"),
        UbKind::InvalidVaList,
        "the va_list was never started, so its bytes are poison"
    );
    let text = "\
function @start(ptr, ...) internal {
block0(v0: ptr):
    va_start v0
    return
}

function @nonvariadic(ptr) internal {
block0(v0: ptr):
    va_start v0
    return
}

function @stale() -> i32 external {
    slot0 = stack_slot 8, align 8
block0:
    v0 = stack_addr slot0
    v1 = iconst.i32 5
    call @start(v0, v1)
    v2 = va_arg.i32 v0
    return v2
}

function @outside() -> i32 external {
    slot0 = stack_slot 8, align 8
block0:
    v0 = stack_addr slot0
    call @nonvariadic(v0)
    v1 = iconst.i32 0
    return v1
}
";
    assert_eq!(undefined(text, "stale"), UbKind::InvalidVaList);
    assert_eq!(undefined(text, "outside"), UbKind::VaStartOutsideVariadic);
}

#[test]
fn review_byval_parameters_are_private_copies() {
    let text = r"abi lowered
function @change(ptr byval(size 4, align 4)) external {
block0(v0: ptr):
 v1 = iconst.i32 9
 store.i32 v1, v0, align 4
 return
}
function @main() -> i32 external {
 slot0 = stack_slot 4, align 4
block0:
 v0 = stack_addr slot0
 v1 = iconst.i32 7
 store.i32 v1, v0, align 4
 call @change(v0)
 v2 = load.i32 v0, align 4
 return v2
}
";
    assert_eq!(returned(text, "main"), int(7));
}

#[test]
fn review_byval_copies_pointer_provenance_and_poison() {
    let text = r#"abi lowered
 global @g internal size 4, align 4 = bytes "2a000000"
 function @read(ptr byval(size 16, align 8)) -> i32 internal {
 block0(v0: ptr):
     v1 = load.ptr v0, align 8
     v2 = load.i32 v1, align 4
     v3 = iconst.i64 8
     v4 = ptr_add v0, v3
     v5 = load.i32 v4, align 4
     return v2
 }
 function @main() -> i32 external {
     slot0 = stack_slot 16, align 8
 block0:
     v0 = stack_addr slot0
     v1 = global_addr @g
     store.ptr v1, v0, align 8
     v2 = call @read(v0)
     return v2
 }
 "#;
    assert_eq!(returned(text, "main"), int(42));
    assert_eq!(
        returned(&text.replacen("return v2", "return v5", 1), "main"),
        RuntimeValue::Poison
    );
}

#[test]
fn review_byval_copy_dies_with_its_frame() {
    let text = r"
abi lowered
function @leak(ptr byval(size 4, align 4)) -> ptr internal {
block0(v0: ptr):
    return v0
}
function @main() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = iconst.i32 7
    store.i32 v1, v0, align 4
    v2 = call @leak(v0)
    v3 = load.i32 v2, align 4
    return v3
}
";
    assert_eq!(undefined(text, "main"), UbKind::DanglingPointer);
}

#[test]
fn review_byval_copy_preserves_dangling_pointer_provenance() {
    let text = r"
abi lowered
function @leak() -> ptr internal {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    return v0
}
function @read(ptr byval(size 8, align 8)) -> i32 internal {
block0(v0: ptr):
    v1 = load.ptr v0, align 8
    v2 = load.i32 v1, align 4
    return v2
}
function @main() -> i32 external {
    slot0 = stack_slot 8, align 8
block0:
    v0 = stack_addr slot0
    v1 = call @leak()
    store.ptr v1, v0, align 8
    v2 = call @read(v0)
    return v2
}
";
    assert_eq!(undefined(text, "main"), UbKind::DanglingPointer);
}

/// `return_address` names the caller: the host for the entry function, and
/// the call instruction otherwise, so one site returns one address and two
/// sites two. Every one lies above the addresses memory hands out.
#[test]
fn return_addresses_name_their_call_sites_above_every_object() {
    let text = "\
function @site() -> i64 internal {
block0:
    v0 = return_address
    v1 = ptrtoint.i64 v0
    return v1
}

function @entry() -> i64 external {
block0:
    v0 = return_address
    v1 = ptrtoint.i64 v0
    return v1
}

function @same() -> i32 external {
block0:
    v0 = iconst.i32 0
    jump block1(v0, v0)
block1(v1: i32, v2: i32):
    v3 = call @site()
    v4 = iconst.i64 -9223372036854775808
    v5 = icmp.i64 uge v3, v4
    v6 = zext.i32 v5
    v7 = iadd.i32 v2, v6
    v8 = iconst.i32 1
    v9 = iadd.i32 v1, v8
    v10 = iconst.i32 3
    v11 = icmp.i32 ult v9, v10
    brif v11, block1(v9, v7), block2
block2:
    v12 = call @site()
    v13 = icmp.i64 ne v12, v3
    v14 = zext.i32 v13
    v15 = iconst.i32 10
    v16 = imul.i32 v14, v15
    v17 = iadd.i32 v7, v16
    v18 = func_addr @site
    v19 = call_indirect v18() : () -> i64
    v20 = icmp.i64 ne v19, v3
    v21 = icmp.i64 ne v19, v12
    v22 = and.i1 v20, v21
    v23 = zext.i32 v22
    v24 = iconst.i32 100
    v25 = imul.i32 v23, v24
    v26 = iadd.i32 v17, v25
    return v26
}
";
    // Three calls from the loop's site agree and lie above the limit (3),
    // the second site differs (10), and so does the indirect one (100).
    assert_eq!(returned(text, "same"), int(113));
    let entry = machine::return_site_address(0).unwrap();
    assert!(entry > super::super::memory::ADDRESS_LIMIT);
    assert_eq!(returned(text, "entry"), int(u128::from(entry)));
    assert_ne!(returned(text, "site"), int(0));
}

/// The return sites end at the top of the address space: a site past it is
/// refused, not wrapped onto an object's or another site's address.
#[test]
fn return_sites_past_the_address_space_are_refused() {
    use machine::return_site_address;
    let first = return_site_address(0).unwrap();
    let last = (u64::MAX - first) / 16;
    assert!(return_site_address(last).unwrap() > u64::MAX - 16);
    assert_eq!(return_site_address(last + 1), None);
    assert_eq!(return_site_address(u64::MAX), None);
    assert_eq!(
        return_site_address(1).unwrap() - return_site_address(0).unwrap(),
        16
    );
}

/// Mutual recursion by `musttail` calls, 1 when `n` is even.
const EVEN: &str = "\
function @even(i64) -> i32 external {
block0(v0: i64):
    v1 = iconst.i64 0
    v2 = icmp.i64 eq v0, v1
    brif v2, block1, block2
block1:
    v3 = iconst.i32 1
    return v3
block2:
    v4 = iconst.i64 1
    v5 = isub.i64 v0, v4
    v6 = musttail call @odd(v5)
    return v6
}

function @odd(i64) -> i32 external {
block0(v0: i64):
    v1 = iconst.i64 0
    v2 = icmp.i64 eq v0, v1
    brif v2, block1, block2
block1:
    v3 = iconst.i32 0
    return v3
block2:
    v4 = iconst.i64 1
    v5 = isub.i64 v0, v4
    v7 = func_addr @even
    v6 = musttail call_indirect v7(v5) : (i64) -> i32
    return v6
}
";

#[test]
fn tail_calls_take_their_callers_frame() {
    // `odd` calls `even` through its address, so that the marker on an
    // indirect call is exercised too.
    let text = EVEN;
    let limits = Limits {
        stack_depth: 4,
        steps: 0,
        ..Limits::default()
    };
    let run = run_text_with(text, "even", &[int(100_001)], limits);
    assert_eq!(
        run.result.unwrap().termination,
        Termination::Returned(Some(int(0)))
    );
    // Ordinary calls need a frame each.
    let plain = text.replace("musttail ", "");
    let run = run_text_with(&plain, "even", &[int(100)], limits);
    assert!(
        matches!(run.result, Err(Trap::StackDepthLimit(_))),
        "{:?}",
        run.result
    );
}

#[test]
fn a_tail_callee_cannot_reach_its_callers_objects() {
    // The caller's frame is gone when the callee runs, as a sibling call
    // releases it: an object of it that the callee finds is freed.
    let text = "\
global @p external size 8, align 8 = zero

function @read() -> i32 external {
block0:
    v0 = global_addr @p
    v1 = load.ptr v0, align 8
    v2 = load.i32 v1, align 4
    return v2
}

function @f() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = iconst.i32 7
    store.i32 v1, v0, align 4
    v2 = global_addr @p
    store.ptr v0, v2, align 8
    v3 = tail call @read()
    return v3
}
";
    assert_eq!(undefined(text, "f"), UbKind::DanglingPointer);
    assert_eq!(returned(&text.replace("tail ", ""), "f"), int(7));
    // An argument that addresses the caller's frame keeps the call an
    // ordinary one, as the native back end does.
    let argument = "\
function @read(ptr) -> i32 external {
block0(v0: ptr):
    v1 = load.i32 v0, align 4
    return v1
}

function @f() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = iconst.i32 7
    store.i32 v1, v0, align 4
    v2 = tail call @read(v0)
    return v2
}
";
    assert_eq!(returned(argument, "f"), int(7));
}
