//! `-fsplit-stack`: the stack-limit check before each prologue, its
//! variants for large frames, variadic and nested functions, dynamic
//! allocation, the object's notes, the bytes a linker rewrites, and the
//! functions refused by name.

use super::*;
use crate::target::Hardening;

/// The options of `-fsplit-stack`, with `relocation` if any.
fn split(relocation: Option<&str>) -> CodeOptions {
    CodeOptions {
        hardening: Hardening {
            split_stack: true,
            ..Hardening::NONE
        },
        relocation: relocation.and_then(crate::target::Relocation::parse),
        ..CodeOptions::default()
    }
}

const KINDS: &str = "\
abi lowered
function @use(ptr) external

function @small(i32) -> i32 external {
block0(v0: i32):
    return v0
}

function @large() external {
    slot0 = stack_slot 300, align 16
block0:
    v0 = stack_addr slot0
    call @use(v0)
    return
}

function @stack_args(i64, i64, i64, i64, i64, i64, i64, i64) -> i64 external {
block0(v0: i64, v1: i64, v2: i64, v3: i64, v4: i64, v5: i64, v6: i64, v7: i64):
    v8 = iadd.i64 v6, v7
    return v8
}

function @va(i32, ...) -> i64 external {
    slot0 = stack_slot 24, align 16
block0(v0: i32):
    v1 = stack_addr slot0
    va_start v1
    v2 = iconst.i64 8
    v3 = ptr_add v1, v2
    v4 = load.ptr v3, align 8
    v5 = load.i64 v4, align 8
    va_end v1
    return v5
}

function @nested(i32, ptr chain) -> i32 internal {
    slot0 = stack_slot 300, align 16
block0(v0: i32, v1: ptr):
    v2 = stack_addr slot0
    call @use(v2)
    v3 = load.i32 v1, align 4
    return v3
}

function @dyn(i64) external {
block0(v0: i64):
    v1 = stack_save
    v2 = dyn_alloca.i64 v0, align 16
    call @use(v2)
    stack_restore v1
    return
}

function @exempt() external no_split_stack {
    slot0 = stack_slot 64, align 16
block0:
    v0 = stack_addr slot0
    call @use(v0)
    return
}
";

/// Each kind of function gets the check GCC writes before its prologue,
/// comparing `%rsp` itself for a frame under 256 bytes and `%rsp` less
/// the frame above that; the direct object equals the assembler's.
#[test]
fn each_function_checks_the_stack_limit_before_its_prologue() {
    for relocation in [None, Some("-fPIC"), Some("-fno-pic")] {
        let text = assembly_with(KINDS, Target::LinuxGnu, split(relocation));
        let small = function_text(&text, "small");
        assert!(
            small.contains(
                "small:\n\t.cfi_startproc\n\tcmpq\t%fs:112, %rsp\n\tjae\t.LMS1\n\tmovl\t$0, \
                 %r10d\n\tmovl\t$0, %r11d\n\tcallq\t__morestack\n\tretq\n.LMS1:\n"
            ),
            "{small}"
        );
        let large = function_text(&text, "large");
        assert!(
            large.contains(
                "\tleaq\t-312(%rsp), %r11\n\tcmpq\t%fs:112, %r11\n\tjae\t.LMS2\n\tmovl\t$312, \
                 %r10d\n\tmovl\t$0, %r11d\n\tcallq\t__morestack\n\tretq\n.LMS2:\n\tsubq\t$312, \
                 %rsp\n"
            ),
            "{large}"
        );
        // Two stack arguments for `__morestack` to copy.
        let stack_args = function_text(&text, "stack_args");
        assert!(stack_args.contains("\tmovl\t$16, %r11d\n"), "{stack_args}");
        // The variable arguments stay where the caller put them: after
        // `__morestack`, above its frame.
        let va = function_text(&text, "va");
        assert!(
            va.contains(
                "\tcallq\t__morestack\n\tretq\n\tleaq\t24(%rbp), \
                 %r11\n\tjmp\t.LMSB4\n.LMS4:\n\tleaq\t8(%rsp), %r11\n.LMSB4:\n"
            ) && va.contains("\tmovq\t%r11, "),
            "{va}"
        );
        // The static chain waits in `%rax`.
        let nested = function_text(&text, "nested");
        assert!(
            nested.contains(
                "\tmovq\t%r10, %rax\n\tmovl\t$312, %r10d\n\tmovl\t$0, \
                 %r11d\n\tcallq\t__morestack\n\tretq\n\tmovq\t%rax, %r10\n.LMS5:\n"
            ),
            "{nested}"
        );
        let dyn_alloca = function_text(&text, "dyn");
        assert!(
            dyn_alloca.contains("\tcmpq\t%fs:112, %rax\n\tjb\t.LMSA")
                && dyn_alloca.contains("\tcallq\t__morestack_allocate_stack_space\n"),
            "{dyn_alloca}"
        );
        assert!(
            !function_text(&text, "exempt").contains("__morestack"),
            "{text}"
        );
        assert!(
            text.contains(
                "\t.section\t.note.GNU-split-stack,\"\",@progbits\n\t.section\t.note.\
                 GNU-no-split-stack,\"\",@progbits\n"
            ),
            "{text}"
        );
    }
}

/// The first bytes of a checked function are those a linker (LLD's
/// `adjustPrologueForCrossSplitStack`, gold's `do_calls_non_split`) looks
/// for when the function calls code without split stacks: `cmp
/// %fs:0x70,%rsp`, or a `lea` into `%r11` with a 32-bit displacement. A
/// variadic function has `lea 0x18(%rbp),%r11` right after the `ret`
/// that follows the call, which `__morestack_non_split` looks for.
#[test]
fn the_check_has_the_bytes_linkers_rewrite() {
    let text = assembly_with(KINDS, Target::LinuxGnu, split(None));
    let arena = Bump::new();
    let code = super::super::machine_code(&text, &arena).unwrap();
    let bytes = |name: &str| {
        code.iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .bytes
    };
    let compare = [0x64, 0x48, 0x3B, 0x24, 0x25, 0x70, 0, 0, 0];
    assert_eq!(bytes("small")[..9], compare);
    assert_eq!(bytes("va")[..9], compare);
    let large = bytes("large");
    assert_eq!(large[..8], [0x4C, 0x8D, 0x9C, 0x24, 0xC8, 0xFE, 0xFF, 0xFF]);
    let va = bytes("va");
    let ret = va.iter().position(|&byte| byte == 0xC3).unwrap();
    assert_eq!(va[ret + 1..ret + 5], [0x4C, 0x8D, 0x5D, 0x18]);
}

/// Without `-fsplit-stack` nothing of it is written, and a unit whose
/// functions are all exempt writes no note.
#[test]
fn units_without_split_stacks_write_none_of_it() {
    let text = assembly(KINDS, Target::LinuxGnu);
    assert!(
        !text.contains("morestack") && !text.contains("split-stack") && !text.contains("%fs:112"),
        "{text}"
    );
    let exempt = "abi lowered\nfunction @f() -> i32 external no_split_stack {\nblock0:\n    v0 = \
                  iconst.i32 1\n    return v0\n}\n";
    let text = assembly_with(exempt, Target::LinuxGnu, split(None));
    assert!(
        !text.contains("morestack") && !text.contains("split-stack"),
        "{text}"
    );
}

/// A function whose registers the check would change before saving them,
/// one that calls `__builtin_apply`, and a nested function that reads its
/// variable arguments are refused by name.
#[test]
fn functions_split_stacks_cannot_serve_are_refused() {
    let refused = |header: &str, body: &str| {
        let ir = format!("abi lowered\n{header} {{\nblock0:\n{body}    return\n}}\n");
        let arena = Bump::new();
        let module = parse_module(&arena, &ir).unwrap_or_else(|error| panic!("{error}\n{ir}"));
        let mut text = String::new();
        super::super::emit_assembly_with(&module, Target::LinuxGnu, split(None), &mut text)
            .map(|()| text)
            .map_err(|error| error.to_string())
    };
    assert_eq!(
        refused("function @h() external preserve_registers", "").unwrap_err(),
        "-fsplit-stack cannot be given to a function with no_caller_saved_registers, whose %r10 \
         and %r11 the stack-limit check would change before saving them with the native back end \
         (in @h)"
    );
    let ir = "abi lowered\nfunction @n(i32, ptr chain, ...) internal {\n    slot0 = stack_slot \
              24, align 16\nblock0(v0: i32, v1: ptr):\n    v2 = stack_addr slot0\n    va_start \
              v2\n    return\n}\n";
    let arena = Bump::new();
    let module = parse_module(&arena, ir).unwrap();
    let mut text = String::new();
    let error = super::super::emit_assembly_with(&module, Target::LinuxGnu, split(None), &mut text)
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "-fsplit-stack cannot be given to a nested function that reads variable arguments, whose \
         static chain and %al would both need %rax across __morestack with the native back end \
         (in @n)"
    );
    // Only glibc keeps the stack limit the check reads.
    let mut text = String::new();
    let module = parse_module(&arena, "abi lowered\n").unwrap();
    assert_eq!(
        super::super::emit_assembly_with(&module, Target::LinuxMusl, split(None), &mut text)
            .unwrap_err()
            .to_string(),
        "not yet supported by the native back end: -fsplit-stack for a target other than \
         x86_64-unknown-linux-gnu"
    );
    // A naked function has no prologue to check in, as in LLVM.
    let naked = refused("function @k() external naked", "").unwrap();
    assert!(!naked.contains("morestack"), "{naked}");
}
