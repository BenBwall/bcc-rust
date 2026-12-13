//! Sibling-call marking (`tail_calls.rs`): which calls get `tail`, and the
//! frames that keep every call of their function ordinary.

use super::*;

/// The text of `text`'s module after marking, and how many calls were
/// marked.
fn marked(text: &str) -> (String, usize) {
    let arena = Bump::new();
    let mut module = parse(&arena, text);
    let count = mark_tail_calls(&mut module, &Bump::new());
    assert_verifies(&module, text);
    (module.to_string(), count)
}

const DECLARATIONS: &str = "\
function @g(i32) -> i32 external
function @use(ptr) external
function @setjmp(ptr) -> i32 external returns_twice
function @narrow() -> i8 unsigned external
";

#[test]
fn a_call_a_return_of_its_result_follows_is_marked() {
    let (text, count) = marked(&format!(
        "{DECLARATIONS}
function @f(i32) -> i32 external {{
block0(v0: i32):
    v1 = call @g(v0)
    v2 = call @g(v1)
    return v2
}}

function @v(i32) external {{
block0(v0: i32):
    v1 = call @g(v0)
    return
}}

function @not_last(i32) -> i32 external {{
block0(v0: i32):
    v1 = call @g(v0)
    v2 = iconst.i32 1
    v3 = iadd.i32 v1, v2
    return v3
}}

function @other(i32) -> i32 external {{
block0(v0: i32):
    v1 = call @g(v0)
    return v0
}}
"
    ));
    assert_eq!(count, 2, "{text}");
    assert!(
        text.contains("    v1 = call @g(v0)\n    v2 = tail call @g(v1)\n"),
        "{text}"
    );
    assert!(
        text.contains("    v1 = tail call @g(v0)\n    return\n"),
        "{text}"
    );
    assert!(
        !text.contains("tail call @g(v0)\n    v2 = iconst"),
        "{text}"
    );
}

#[test]
fn an_escaping_frame_keeps_its_calls_ordinary() {
    for (case, body) in [
        (
            "an address passed to a call",
            "    slot0 = stack_slot 4, align 4\nblock0(v0: i32):\n    v1 = stack_addr slot0\n    \
             call @use(v1)\n    v2 = call @g(v0)\n    return v2\n",
        ),
        (
            "an address stored",
            "    slot0 = stack_slot 8, align 8\nblock0(v0: i32):\n    v1 = stack_addr slot0\n    \
             v3 = global_addr @p\n    store.ptr v1, v3, align 8\n    v2 = call @g(v0)\n    return \
             v2\n",
        ),
        (
            "an address through a block parameter",
            "    slot0 = stack_slot 4, align 4\nblock0(v0: i32):\n    v1 = stack_addr slot0\n    \
             jump block1(v1)\nblock1(v3: ptr):\n    call @use(v3)\n    v2 = call @g(v0)\n    \
             return v2\n",
        ),
        (
            "a dynamic allocation",
            "block0(v0: i32):\n    v3 = iconst.i64 16\n    v1 = dyn_alloca.i64 v3, align 16\n    v2 \
             = call @g(v0)\n    return v2\n",
        ),
        (
            "a call that returns twice",
            "    slot0 = stack_slot 200, align 16\nblock0(v0: i32):\n    v1 = stack_addr slot0\n    \
             v3 = call @setjmp(v1)\n    v2 = call @g(v0)\n    return v2\n",
        ),
    ] {
        let (text, count) = marked(&format!(
            "global @p external size 8, align 8 = zero\n{DECLARATIONS}\nfunction @f(i32) -> i32 \
             external {{\n{body}}}\n"
        ));
        assert_eq!(count, 0, "{case}: {text}");
    }
}

#[test]
fn a_private_frame_keeps_its_calls_eligible() {
    // Loads, stores, copies and comparisons of a slot's address keep it
    // inside the frame.
    let (text, count) = marked(&format!(
        "{DECLARATIONS}
function @f(i32) -> i32 external {{
    slot0 = stack_slot 8, align 8
block0(v0: i32):
    v1 = stack_addr slot0
    v3 = iconst.i64 4
    v4 = ptr_add v1, v3
    store.i32 v0, v4, align 4
    v5 = load.i32 v4, align 4
    v6 = icmp.ptr eq v1, v4
    v2 = call @g(v5)
    return v2
}}
"
    ));
    assert_eq!(count, 1, "{text}");
}

#[test]
fn a_result_of_another_extension_is_left_alone() {
    let (text, count) = marked(&format!(
        "{DECLARATIONS}
function @f() -> i8 signed external {{
block0:
    v0 = call @narrow()
    return v0
}}
"
    ));
    assert_eq!(count, 0, "{text}");
}

#[test]
fn a_structure_parameter_or_variable_arguments_keep_the_calls_ordinary() {
    // The structure's copy is in the caller's incoming argument area; its
    // address passed on, or stored, would reach memory the callee reuses.
    for (case, body) in [
        (
            "the address passed on",
            "function @f(ptr aggregate(size 32, align 8)) -> i32 external {\nblock0(v0: \
             ptr):\n    call @use(v0)\n    v1 = iconst.i32 0\n    v2 = call @g(v1)\n    \
             return v2\n}\n",
        ),
        (
            "the address stored",
            "function @f(ptr aggregate(size 32, align 8)) -> i32 external {\nblock0(v0: \
             ptr):\n    v3 = global_addr @p\n    store.ptr v0, v3, align 8\n    v1 = \
             iconst.i32 0\n    v2 = call @g(v1)\n    return v2\n}\n",
        ),
        (
            "va_start",
            "function @f(i32, ...) -> i32 external {\n    slot0 = stack_slot 24, align \
             8\nblock0(v0: i32):\n    v1 = stack_addr slot0\n    va_start v1\n    va_end \
             v1\n    v2 = call @g(v0)\n    return v2\n}\n",
        ),
    ] {
        let (text, count) = marked(&format!(
            "global @p external size 8, align 8 = zero\n{DECLARATIONS}\n{body}"
        ));
        assert_eq!(count, 0, "{case}: {text}");
    }
}
