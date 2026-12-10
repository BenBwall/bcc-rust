//! Inline-copy resolution for the interpreter and the native back end
//! (#109): LLVM's always-inliner walk, then external calls.
//! C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.

use std::{
    fmt::Write as _,
    time::Instant,
};

use super::*;

/// Resolves the copies of `text` and returns the module text.
fn resolve(text: &str) -> String {
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, text);
    assert_verifies(&module, "the input");
    resolve_inline_copies(&mut module, &scratch);
    assert_verifies(&module, "the output");
    module.to_string()
}

/// The printed function `name`, header to closing brace.
fn function<'t>(text: &'t str, name: &str) -> &'t str {
    let start = text
        .find(&format!("function @{name}("))
        .unwrap_or_else(|| panic!("@{name} is printed\n{text}"));
    let rest = &text[start..];
    rest.find("\n\n").map_or(rest, |end| &rest[..end])
}

/// A copy of `name` returning `x * callee(x - 1)`.
fn copy(name: &str, callee: &str, control: &str) -> String {
    format!(
        "\
function @{name}.copy(i32) -> i32 internal {control} inline_copy_of @{name} {{
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = isub.i32 v0, v1
    v3 = call @{callee}(v2)
    v4 = imul.i32 v0, v3
    return v4
}}

function @{name}(i32) -> i32 external {control}

"
    )
}

const USER: &str = "\
function @u(i32) -> i32 external {
block0(v0: i32):
    v1 = call @f.copy(v0)
    return v1
}
";

/// A recursive inline body is not inline viable: its caller calls the
/// external definition, as LLVM O0 and Clang O0 do (104, not 24).
#[test]
fn a_recursive_always_inline_copy_calls_the_external_function() {
    let text = resolve(&format!("{}{USER}", copy("f", "f.copy", "alwaysinline")));
    assert!(function(&text, "u").contains("call @f("), "{text}");
    assert!(!function(&text, "f.copy").contains('{'), "{text}");
}

/// With `f` first in module order, `f` is expanded into `u` and `g`, and
/// then `g` calls itself, so `u` calls the external `g` (Clang's 812).
/// With `g` first, `g` is expanded into `f`, and `u` calls the external `f`.
#[test]
fn mutual_recursion_follows_llvm_module_order() {
    let f_first = resolve(&format!(
        "{}{}{USER}",
        copy("f", "g.copy", "alwaysinline"),
        copy("g", "f.copy", "alwaysinline")
    ));
    let u = function(&f_first, "u");
    assert!(
        u.contains("call @g(") && !u.contains("call @f"),
        "{f_first}"
    );
    let g_first = resolve(&format!(
        "{}{}{USER}",
        copy("g", "f.copy", "alwaysinline"),
        copy("f", "g.copy", "alwaysinline")
    ));
    let u = function(&g_first, "u");
    assert!(
        u.contains("call @f(") && !u.contains("call @g"),
        "{g_first}"
    );
}

/// A body that calls neither itself nor its external function is expanded
/// at every call, so no call of the external definition remains.
#[test]
fn a_viable_always_inline_copy_is_expanded() {
    let text = resolve(&format!(
        "{}function @h(i32) -> i32 external\n\n{USER}",
        copy("f", "h", "alwaysinline")
    ));
    let u = function(&text, "u");
    assert!(u.contains("call @h(") && !u.contains("call @f"), "{text}");
}

/// A plain inline copy is only the LLVM back end's `available_externally`
/// body: nothing expands it, and the module loses its body.
#[test]
fn a_plain_inline_copy_is_dropped() {
    let text = resolve(&format!(
        "{}function @h(i32) -> i32 external\n\n{USER}",
        copy("f", "h", "")
    ));
    assert!(function(&text, "u").contains("call @f("), "{text}");
    assert!(!function(&text, "f.copy").contains('{'), "{text}");
}

/// LLVM expands a weak `always_inline` definition, although the linker may
/// choose a strong definition for calls that remain.
#[test]
fn a_weak_always_inline_definition_is_expanded() {
    let text = resolve(
        "\
function @f(i32) -> i32 weak alwaysinline {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = iadd.i32 v0, v1
    return v2
}

function @u(i32) -> i32 external {
block0(v0: i32):
    v1 = call @f(v0)
    return v1
}
",
    );
    assert!(!function(&text, "u").contains("call"), "{text}");
}

/// An internal `always_inline` function is expanded too, a GNU nested one
/// with its static chain among them, as LLVM's always-inliner and GCC do at
/// -O0: the frame address it takes is its caller's.
/// GNU extension: GCC manual, "Common Function Attributes", `always_inline`.
#[test]
fn internal_always_inline_functions_are_expanded() {
    let text = resolve(
        "\
function @main() -> i32 external {
    slot0 = stack_slot 16, align 8
block0:
    v0 = stack_addr slot0
    v1 = call @frame.0(v0)
    v2 = frame_address
    v3 = icmp.ptr ne v1, v2
    v4 = zext.i32 v3
    return v4
}

function @frame.0(ptr chain) -> ptr internal alwaysinline {
block0(v0: ptr):
    v1 = frame_address
    return v1
}

function @twice(i32) -> i32 internal alwaysinline {
block0(v0: i32):
    v1 = iadd.i32 v0, v0
    return v1
}

function @u(i32) -> i32 external {
block0(v0: i32):
    v1 = call @twice(v0)
    return v1
}
",
    );
    assert!(!function(&text, "main").contains("call"), "{text}");
    assert!(!function(&text, "u").contains("call"), "{text}");
}

/// LLVM expands a body that allocates dynamically, bracketing it with a
/// stack save and restore, and a variadic body that does not start its
/// argument list; so does the resolution, rather than calling the external
/// definition (#109 review).
#[test]
fn dynamic_allocation_and_variadic_bodies_are_expanded() {
    let vla = resolve(
        "\
function @f.copy(i64) -> i32 internal alwaysinline inline_copy_of @f {
block0(v0: i64):
    v1 = dyn_alloca.i64 v0, align 16
    v2 = iconst.i32 7
    store.i32 v2, v1, align 4
    v3 = load.i32 v1, align 4
    return v3
}

function @f(i64) -> i32 external alwaysinline

function @u(i64) -> i32 external {
block0(v0: i64):
    v1 = call @f.copy(v0)
    return v1
}
",
    );
    let u = function(&vla, "u");
    assert!(!u.contains("call"), "{vla}");
    // The save precedes the expanded body; the restore begins the block
    // that continues after it.
    assert!(
        u.contains("v1 = stack_save\n    jump block2")
            && u.contains("block1(v2: i32):\n    stack_restore v1\n    return v2")
            && u.contains("dyn_alloca"),
        "{vla}"
    );
    let variadic = resolve(
        "\
function @f.copy(i32, ...) -> i32 internal alwaysinline inline_copy_of @f {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = iadd.i32 v0, v1
    return v2
}

function @f(i32, ...) -> i32 external alwaysinline

function @u(i32) -> i32 external {
block0(v0: i32):
    v1 = call @f.copy(v0, v0)
    return v1
}
",
    );
    assert!(!function(&variadic, "u").contains("call"), "{variadic}");
}

/// An internal `always_inline` function returning its argument plus one,
/// with `attributes` after its inline control.
fn helper(name: &str, attributes: &str) -> String {
    format!(
        "\
function @{name}(i32) -> i32 internal alwaysinline{attributes} {{
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = iadd.i32 v0, v1
    return v2
}}

"
    )
}

/// GCC and LLVM emit no code for an internal `always_inline` function once
/// every call of it is expanded, and neither does the resolution: a body
/// kept beside its copies assembled an assembly statement's label twice.
/// A function that only such a body named goes with it.
#[test]
fn an_expanded_internal_always_inline_function_loses_its_body() {
    let text = resolve(
        &format!(
            "{}function @outer(i32) -> i32 internal alwaysinline {{
block0(v0: i32):
    v1 = call @inner(v0)
    return v1
}}

function @uncalled() -> ptr internal alwaysinline {{
block0:
    v0 = func_addr @only_uncalled
    return v0
}}

{}{USER}",
            helper("inner", ""),
            helper("only_uncalled", ""),
        )
        .replace("@f.copy", "@outer"),
    );
    assert!(!function(&text, "u").contains("call"), "{text}");
    for name in ["inner", "outer", "uncalled", "only_uncalled"] {
        assert!(!function(&text, name).contains('{'), "{name}\n{text}");
    }
}

/// What still names an internal `always_inline` function keeps its body:
/// an address a function takes or a global holds, an alias, a constructor,
/// a call that could not be expanded, and `used`.
#[test]
fn a_named_internal_always_inline_function_keeps_its_body() {
    let text = resolve(&format!(
        "\
global @table internal constant size 8, align 8 = bytes \"0000000000000000\" relocs [0: @held]

constructor @first priority 101

{}{}{}{}{}{}function @again(i32) -> i32 internal alwaysinline {{
block0(v0: i32):
    v1 = call @again(v0)
    return v1
}}

function @other(i32) -> i32 external alias @aliased

function @u(i32) -> i32 external {{
block0(v0: i32):
    v1 = call @held(v0)
    v2 = call @taken(v1)
    v3 = call @aliased(v2)
    v4 = call @marked(v3)
    v5 = call @again(v4)
    v6 = func_addr @taken
    return v5
}}
",
        helper("held", ""),
        helper("taken", ""),
        helper("aliased", ""),
        helper("marked", " used"),
        helper("unnamed", ""),
        "function @first() internal alwaysinline {\nblock0:\n    return\n}\n\n",
    ));
    let u = function(&text, "u");
    assert!(
        u.contains("call @again(") && !u.contains("call @held"),
        "{text}"
    );
    for name in ["held", "taken", "aliased", "marked", "first", "again"] {
        assert!(function(&text, name).contains('{'), "{name}\n{text}");
    }
    assert!(!function(&text, "unnamed").contains('{'), "{text}");
}

/// A copy brings its body's calls with it, and those are expanded in turn
/// whatever the order of the calls in the caller: the walk reads each block
/// once, the copied ones for what they brought.
#[test]
fn calls_a_copy_brings_are_expanded() {
    let text = resolve(
        "\
function @first(i32) -> i32 internal alwaysinline {
block0(v0: i32):
    v1 = call @third(v0)
    v2 = call @second(v1)
    return v2
}

function @second(i32) -> i32 internal alwaysinline {
block0(v0: i32):
    v1 = call @third(v0)
    return v1
}

function @third(i32) -> i32 internal alwaysinline {
block0(v0: i32):
    v1 = call @h(v0)
    return v1
}

function @h(i32) -> i32 external

function @u(i32) -> i32 external {
block0(v0: i32):
    v1 = call @third(v0)
    v2 = call @second(v1)
    v3 = call @first(v2)
    return v3
}
",
    );
    let u = function(&text, "u");
    assert_eq!(u.matches("call @h(").count(), 4, "{text}");
    assert_eq!(u.matches("call").count(), 4, "{text}");
}

/// A function that calls `n` different `always_inline` bodies is read once,
/// not once for each body: 16,000 one-line helpers called from one function
/// took 25 s at `-O0` where keeping the calls took 5 s. Four times the
/// bodies may take eight times as long; the square would be sixteen.
#[test]
fn expanding_many_bodies_into_one_function_is_linear() {
    let time = |bodies: usize| {
        let mut text = String::new();
        for body in 0..bodies {
            text.push_str(&helper(&format!("f{body}"), ""));
        }
        text.push_str("function @u(i32) -> i32 external {\nblock0(v0: i32):\n");
        for body in 0..bodies {
            writeln!(text, "    v{} = call @f{body}(v{body})", body + 1).unwrap();
        }
        writeln!(text, "    return v{bodies}\n}}").unwrap();
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse(&arena, &text);
        let start = Instant::now();
        resolve_inline_copies(&mut module, &scratch);
        let elapsed = start.elapsed();
        let text = module.to_string();
        assert!(!text.contains("call"), "{bodies} bodies");
        assert_eq!(text.matches('{').count(), 1, "{bodies} bodies");
        elapsed
    };
    let (few, many) = (time(3_000), time(12_000));
    eprintln!("3,000 bodies: {few:?}; 12,000 bodies: {many:?}");
    assert!(
        many < 8 * few + std::time::Duration::from_millis(250),
        "12,000 bodies took {many:?} and 3,000 took {few:?}"
    );
}

/// A chain of `always_inline` bodies, each calling the next and the first
/// defined first, comes into a caller one body at a time, each copy
/// bringing the next call. Each round reads only the blocks the round
/// before copied in: stepping over the blocks already read made the chain
/// cost its length cubed. The functions of the chain each take the rest of
/// it, so the square is what expanding them costs; four times the bodies
/// may take 32 times as long, and the cube would be 64.
#[test]
fn expanding_a_chain_of_bodies_reads_each_block_once() {
    let time = |bodies: usize| {
        let mut text = String::new();
        for body in 0..bodies {
            let next = if body + 1 == bodies {
                "h".to_owned()
            } else {
                format!("f{}", body + 1)
            };
            writeln!(
                text,
                "function @f{body}(i32) -> i32 internal alwaysinline {{\nblock0(v0: i32):\n    v1 \
                 = call @{next}(v0)\n    return v1\n}}\n"
            )
            .unwrap();
        }
        text.push_str(
            "function @h(i32) -> i32 external\n\nfunction @u(i32) -> i32 external {\nblock0(v0: \
             i32):\n    v1 = call @f0(v0)\n    return v1\n}\n",
        );
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse(&arena, &text);
        let start = Instant::now();
        resolve_inline_copies(&mut module, &scratch);
        let elapsed = start.elapsed();
        let text = module.to_string();
        assert_eq!(text.matches("call").count(), 1, "{bodies} bodies");
        assert_eq!(text.matches('{').count(), 1, "{bodies} bodies");
        elapsed
    };
    let (few, many) = (time(150), time(600));
    eprintln!("150 bodies: {few:?}; 600 bodies: {many:?}");
    assert!(
        many < 32 * few + std::time::Duration::from_millis(250),
        "600 bodies took {many:?} and 150 took {few:?}"
    );
}
