//! Sibling calls (`isel/sibling.rs`): the epilogue and a jump in place of
//! a marked call and its return, and what stays an ordinary call or is
//! refused.

use super::*;

const CALLEES: &str = "\
abi lowered
function @g(i32) -> i32 external
function @many(i64, i64, i64, i64, i64, i64, i64, i64) -> i64 external
";

#[test]
fn a_marked_call_becomes_a_jump_after_the_epilogue() {
    let ir = format!(
        "{CALLEES}
function @f(i32) -> i32 external {{
block0(v0: i32):
    v1 = tail call @g(v0)
    return v1
}}

function @p(ptr, i32) -> i32 external {{
block0(v0: ptr, v1: i32):
    v2 = musttail call_indirect v0(v1) : (i32) -> i32
    return v2
}}
"
    );
    let text = assembly(&ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains("\tjmp\tg@PLT\n"), "{f}");
    assert!(!f.contains("callq") && !f.contains("retq"), "{f}");
    let p = function_text(&text, "p");
    assert!(p.contains("\tjmpq\t*%r11\n") && !p.contains("retq"), "{p}");
    // Win64 ends an epilogue with `rex64 jmpq` through a register.
    let text = assembly(&ir, Target::WindowsGnu);
    assert!(function_text(&text, "f").contains("\tjmp\tg\n"), "{text}");
    assert!(
        function_text(&text, "p").contains("\trex64\n\tjmpq\t*%rax\n"),
        "{text}"
    );
}

#[test]
fn stack_arguments_go_to_the_callers_own_area() {
    // Eight integers: two on the stack, where `f` received its own two.
    let ir = format!(
        "{CALLEES}
function @f(i64, i64, i64, i64, i64, i64, i64, i64) -> i64 external {{
block0(v0: i64, v1: i64, v2: i64, v3: i64, v4: i64, v5: i64, v6: i64, v7: i64):
    v8 = musttail call @many(v7, v6, v5, v4, v3, v2, v1, v0)
    return v8
}}
"
    );
    let text = assembly(&ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains("\tjmp\tmany@PLT\n"), "{f}");
    // Above the return address and the one push: the seventh argument is
    // `v1`, the eighth `v0`.
    assert!(
        f.contains("\tmovq\t%rsi, 16(%rsp)\n") && f.contains("\tmovq\t%rdi, 24(%rsp)\n"),
        "{f}"
    );
}

#[test]
fn a_call_with_more_stack_arguments_is_ordinary_or_refused() {
    let call = |marker: &str| {
        format!(
            "{CALLEES}
function @f(i64) -> i64 external {{
block0(v0: i64):
    v1 = {marker} call @many(v0, v0, v0, v0, v0, v0, v0, v0)
    return v1
}}
"
        )
    };
    let text = assembly(&call("tail"), Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains("callq\tmany@PLT") && f.contains("retq"), "{f}");
    assert_eq!(
        refusal(&call("musttail"), Target::LinuxGnu),
        "the native back end cannot make the tail call 'musttail' requires: the callee takes more \
         stack arguments than the calling function received (in @f)"
    );
}

#[test]
fn an_address_of_the_frame_keeps_the_call_ordinary() {
    let ir = "\
abi lowered
function @read(ptr) -> i32 external

function @f() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = tail call @read(v0)
    return v1
}
";
    let text = assembly(ir, Target::LinuxGnu);
    assert!(
        function_text(&text, "f").contains("callq\tread@PLT"),
        "{text}"
    );
}

#[test]
fn a_guarded_frame_checks_its_guard_before_the_jump() {
    let ir = format!(
        "{CALLEES}
function @f(ptr, i32) -> i32 external {{
    slot0 = stack_slot 16, align 16
block0(v0: ptr, v1: i32):
    v2 = stack_addr slot0
    store.i32 v1, v2, align 4
    v3 = load.i32 v2, align 4
    v4 = tail call_indirect v0(v3) : (i32) -> i32
    return v4
}}
"
    );
    let mut code = CodeOptions::default();
    code.hardening.stack_protector = crate::target::StackProtector::All;
    let text = assembly_with(&ir, Target::LinuxGnu, code);
    let f = function_text(&text, "f");
    // The callee's address is in %r11, so the check compares through %r10.
    let check = f.find("xorq\t%fs:40, %r10").expect(f);
    let jump = f.find("jmpq\t*%r11").expect(f);
    assert!(check < jump && !f.contains("retq"), "{f}");
}

#[test]
fn the_callers_own_structure_and_variable_arguments_keep_the_call() {
    // The structure's copy is in the incoming area the callee's stack
    // arguments would overwrite.
    let structure = "\
abi lowered
function @g(i64, i64, i64, i64, i64, i64, i64, i64, i64, ptr) -> i64 external

function @f(ptr byval(size 32, align 8)) -> i64 external {
block0(v0: ptr):
    v1 = iconst.i64 9
    v2 = tail call @g(v1, v1, v1, v1, v1, v1, v1, v1, v1, v0)
    return v2
}
";
    let text = assembly(structure, Target::LinuxGnu);
    assert!(function_text(&text, "f").contains("callq\tg@PLT"), "{text}");
    assert!(
        refusal(
            &structure.replace("tail call", "musttail call"),
            Target::LinuxGnu
        )
        .contains("an argument addresses the calling function's frame"),
    );
    // A `va_list` may address the variable arguments the frame holds.
    let variadic = "\
abi lowered
function @vg(ptr, ptr) -> i32 external

function @f(ptr, ...) -> i32 external {
    slot0 = stack_slot 8, align 8
block0(v0: ptr):
    v1 = stack_addr slot0
    va_start v1
    v2 = load.ptr v1, align 8
    v3 = tail call @vg(v0, v2)
    return v3
}
";
    for target in [Target::WindowsMsvc, Target::WindowsGnu] {
        let text = assembly(variadic, target);
        assert!(function_text(&text, "f").contains("callq\tvg"), "{text}");
    }
}
