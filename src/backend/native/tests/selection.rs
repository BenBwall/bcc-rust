//! Instruction selection, frames and refusals, checked on the assembly of
//! small textual modules.

use super::{
    assembly,
    assembly_with,
    framed_assembly,
    function_text,
    refusal,
    with_allocation,
    with_selection,
};
use crate::{
    backend::native::mir::{
        MBlock,
        MInst,
        Operand,
        Reg,
        Width,
    },
    ir::Entity,
    target::{
        CodeOptions,
        Relocation,
        Target,
        TlsModel,
    },
};

const ADD: &str = "abi lowered
function @add(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iadd.i32 nsw v0, v1
    return v2
}
";

#[test]
fn hints_turn_a_two_address_add_into_one_instruction() {
    let text = assembly(ADD, Target::LinuxGnu);
    let add = function_text(&text, "add");
    assert!(add.contains("addl\t%esi, %edi"), "{add}");
    assert!(add.contains("movq\t%rdi, %rax"), "{add}");
    assert!(
        !add.contains("subq"),
        "a leaf without slots needs no frame:\n{add}"
    );
    let text = assembly(ADD, Target::WindowsGnu);
    let add = function_text(&text, "add");
    assert!(add.contains("addl\t%edx, %ecx"), "{add}");
}

/// An assumption is the optimizer's alone: the native back end emits
/// nothing for it, nor for what only its condition needs, so the code is
/// the code without it. MSVC extension: Microsoft Learn, "__assume".
#[test]
fn assumptions_emit_no_code() {
    let with = assembly(
        "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = icmp.i32 sgt v0, v1
    v3 = zext.i8 v2
    v4 = iconst.i8 0
    v5 = icmp.i8 ne v3, v4
    assume.i1 v5
    v6 = iadd.i32 v0, v0
    return v6
}
",
        Target::LinuxGnu,
    );
    let without = assembly(
        "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iadd.i32 v0, v0
    return v1
}
",
        Target::LinuxGnu,
    );
    assert_eq!(function_text(&with, "f"), function_text(&without, "f"));
}

#[test]
fn constants_become_immediates_and_compares_fuse_into_branches() {
    let text = assembly(
        "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 5
    v2 = iadd.i32 v0, v1
    v3 = iconst.i32 100
    v4 = icmp.i32 slt v2, v3
    brif v4, block1, block2
block1:
    return v2
block2:
    v5 = icmp.i32 ult v0, v3
    v6 = zext.i32 v5
    return v6
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    // `v0` lives on, so the addition is a `lea` rather than `mov` and `add`.
    assert!(f.contains("leaq\t5(%rdi), "), "{f}");
    assert!(f.contains("cmpl\t$100, "), "{f}");
    assert!(f.contains("\tjl\t") || f.contains("\tjge\t"), "{f}");
    assert!(!f.contains("setl"), "the branch compare is fused:\n{f}");
    assert!(f.contains("setb"), "the unfused compare materializes:\n{f}");
    assert!(f.contains("movzbl"), "{f}");
}

#[test]
fn division_and_variable_shifts_use_their_fixed_registers() {
    let text = assembly(
        "abi lowered
function @f(i32, i32, i64, i64) -> i64 external {
block0(v0: i32, v1: i32, v2: i64, v3: i64):
    v4 = sdiv.i32 v0, v1
    v5 = urem.i64 v2, v3
    v6 = sext.i64 v4
    v7 = shl.i64 v5, v6
    v8 = lshr.i64 v7, v3
    return v8
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(f.contains("cltd\n\tidivl\t"), "{f}");
    assert!(f.contains("movl\t$0, %edx\n\tdivq\t"), "{f}");
    assert!(f.contains("shlq\t%cl, "), "{f}");
    assert!(f.contains("shrq\t%cl, "), "{f}");
    assert!(
        !f.contains("idivl\t%eax") && !f.contains("idivl\t%edx"),
        "{f}"
    );
}

#[test]
fn narrow_right_shifts_and_compares_read_exactly_their_bits() {
    let text = assembly(
        "abi lowered
function @f(i8, i8, i16) -> i32 external {
block0(v0: i8, v1: i8, v2: i16):
    v3 = ashr.i8 v0, v1
    v4 = iconst.i16 3
    v5 = lshr.i16 v2, v4
    v6 = icmp.i8 slt v3, v0
    v7 = icmp.i16 eq v5, v2
    v8 = and.i1 v6, v7
    v9 = zext.i32 v8
    return v9
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(
        f.contains("movsbl"),
        "an arithmetic shift sign-extends:\n{f}"
    );
    assert!(f.contains("movzwl"), "a logical shift zero-extends:\n{f}");
    assert!(f.contains("cmpb\t"), "{f}");
    assert!(f.contains("cmpw\t"), "{f}");
}

const MEMORY: &str = "abi lowered
global @counter external size 8, align 8 = zero
global @other external size 8, align 8
function @f(i64) -> i64 external {
    slot0 = stack_slot 16, align 8
block0(v0: i64):
    v1 = stack_addr slot0
    v2 = iconst.i64 8
    v3 = ptr_add v1, v2
    store.i64 v0, v3, align 8
    v4 = load.i64 v3, align 8
    v5 = global_addr @counter
    store.i64 v4, v5, align 8
    v6 = global_addr @other
    v7 = load.i64 v6, align 8
    return v7
}
";

#[test]
fn addresses_fold_into_memory_operands() {
    let text = assembly(MEMORY, Target::LinuxGnu);
    let f = function_text(&text, "f");
    // The leaf's slot is in the red zone.
    assert!(f.contains("movq\t%rdi, -8(%rsp)"), "{f}");
    assert!(
        f.contains("counter(%rip)"),
        "a defined global is RIP-relative:\n{f}"
    );
    assert!(
        f.contains("other@GOTPCREL(%rip)"),
        "an undefined global goes through the GOT on ELF:\n{f}"
    );
    assert!(!f.contains("leaq"), "no address needs a register:\n{f}");
    assert!(text.contains("\t.bss\n\t.globl\tcounter"), "{text}");
    let text = assembly(MEMORY, Target::WindowsGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("other(%rip)"),
        "COFF references any symbol directly:\n{f}"
    );
}

#[test]
fn read_only_addresses_go_where_the_loader_can_relocate_them() {
    let ir = "abi lowered
global @text internal constant size 3, align 1 = bytes \"686900\"
global @table external constant size 16, align 8 = bytes \"00000000000000000000000000000000\" \
              relocs [0: @text, 8: @text + 1]
";
    let text = assembly(ir, Target::LinuxGnu);
    assert!(
        text.contains(".section\t.data.rel.ro,\"aw\",@progbits\n\t.globl\ttable\n"),
        "a PIE relocates the table at load time:\n{text}"
    );
    assert!(
        text.contains(".section\t.rodata\n\t.p2align\t0\n"),
        "{text}"
    );
    let text = assembly(ir, Target::WindowsGnu);
    assert!(!text.contains(".data.rel.ro"), "{text}");
    assert!(
        text.contains(".section\t.rdata,\"dr\"\n\t.globl\ttable\n"),
        "{text}"
    );
}

const CALLS: &str = "abi lowered
global @fmt internal constant size 4, align 1 = bytes \"25640a00\"
function @printf(ptr, ...) -> i32 external
function @seven(i32, i32, i32, i32, i32, i32, i32) -> i32 external
function @narrow(i8 signext) -> i8 signext external
function @main() -> i32 external {
block0:
    v0 = iconst.i32 1
    v1 = call @seven(v0, v0, v0, v0, v0, v0, v0)
    v2 = global_addr @fmt
    v3 = call @printf(v2, v1)
    v4 = iconst.i8 200
    v5 = call @narrow(v4)
    v6 = sext.i32 v5
    return v6
}
";

#[test]
fn calls_place_arguments_by_convention() {
    let text = assembly(CALLS, Target::LinuxGnu);
    let main = function_text(&text, "main");
    assert!(
        main.contains(", 0(%rsp)"),
        "the seventh argument is on the stack:\n{main}"
    );
    assert!(main.contains("callq\tseven@PLT"), "{main}");
    assert!(
        main.contains("movl\t$0, %eax\n\tcallq\tprintf@PLT"),
        "{main}"
    );
    assert!(!main.contains("__main"), "{main}");
    let text = assembly(CALLS, Target::WindowsGnu);
    let main = function_text(&text, "main");
    assert!(
        main.contains("callq\t__main"),
        "MinGW's main runs constructors:\n{main}"
    );
    assert!(
        main.contains(", 32(%rsp)"),
        "the fifth argument follows the home area:\n{main}"
    );
    assert!(main.contains(", 48(%rsp)"), "{main}");
    assert!(!main.contains("movl\t$0, %eax\n\tcallq\tprintf"), "{main}");
    assert!(main.contains("callq\tprintf\n"), "{main}");
}

#[test]
fn frames_keep_the_stack_aligned_and_probe_large_windows_frames() {
    let ir = "abi lowered
function @g(ptr) external
function @f() external {
    slot0 = stack_slot 10000, align 16
block0:
    v0 = stack_addr slot0
    call @g(v0)
    return
}
";
    let text = assembly(ir, Target::WindowsGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("movl\t$10040, %eax\n\tcallq\t___chkstk_ms\n\tsubq\t%rax, %rsp"),
        "{f}"
    );
    assert!(f.contains(".seh_stackalloc 10040"), "{f}");
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains("subq\t$10008, %rsp"), "{f}");
    assert!(f.contains(".cfi_def_cfa_offset 10016"), "{f}");
}

#[test]
fn switches_become_compare_chains_with_edge_blocks() {
    let text = assembly(
        "abi lowered
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 10
    v2 = iconst.i32 20
    switch v0, block1(v1), [1: block1(v2), 2: block2, 7: block1(v0)]
block1(v3: i32):
    return v3
block2:
    return v0
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    for case in ["$1", "$2", "$7"] {
        assert!(f.contains(&format!("cmpl\t{case}, ")), "{f}");
    }
    assert!(f.matches("\tje\t").count() >= 2, "{f}");
}

#[test]
fn thread_locals_in_named_sections_are_refused() {
    let message = refusal(
        "abi lowered
global @t external thread_local size 4, align 4 section \"tls_here\" = zero
",
        Target::LinuxGnu,
    );
    assert_eq!(
        message,
        "not yet supported by the native back end: a thread-local global in a named section (in \
         @t)"
    );
}

#[test]
fn frame_and_return_addresses_read_the_frame_a_frame_pointer_would_build() {
    let text = assembly(
        "abi lowered
function @f() -> ptr external {
block0:
    v0 = return_address
    v1 = frame_address
    v2 = ptr_add v1, v0
    return v2
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    // `%rbp` is pushed first, at CFA - 16, the frame address; the return
    // address is at CFA - 8, right above it.
    let push = f.find("\tpushq\t%rbp").expect(f);
    assert!(!f[..push].contains("pushq"), "{f}");
    assert!(f.contains("movq\t8(%rsp), %"), "{f}");
    assert!(
        f.contains("leaq\t(%rsp), %") || f.contains("leaq\t0(%rsp), %"),
        "{f}"
    );
}

/// On Win64 the frame address is the establisher frame, `%rsp` after the
/// prologue, as LLVM computes `llvm.frameaddress`: the Microsoft C
/// runtime's `longjmp` unwinds to the frame `_setjmp` records and fails
/// with `STATUS_BAD_STACK` for any other address.
#[test]
fn win64_frame_addresses_are_establisher_frames() {
    for target in [Target::WindowsMsvc, Target::WindowsGnu] {
        let text = assembly(
            "abi lowered
global @buffer external size 256, align 16 = zero
function @_setjmp(ptr, ptr) -> i32 external returns_twice
function @f() -> i32 external {
    slot0 = stack_slot 64, align 16
block0:
    v0 = global_addr @buffer
    v1 = frame_address
    v2 = call @_setjmp(v0, v1)
    v3 = stack_addr slot0
    store.i32 v2, v3, align 4
    v4 = load.i32 v3, align 4
    return v4
}
",
            target,
        );
        let f = function_text(&text, "f");
        let end = f.find(".seh_endprologue").expect(f);
        assert!(
            f[end..].contains("leaq\t0(%rsp), %rdx") || f[end..].contains("movq\t%rsp, %rdx"),
            "{target:?}: {f}"
        );
    }
}

#[test]
fn mingw_reaches_undefined_data_through_refptr_stubs() {
    // #69: data the module does not define may be in a DLL, which MinGW's
    // auto-import relocates through a 64-bit stub, as Clang reaches it; a
    // 32-bit RIP-relative operand would fail beyond 2 GiB. Defined data,
    // functions (import thunks) and unused declarations stay direct, and
    // MSVC, which does not auto-import, addresses undefined data directly
    // as Clang does.
    let ir = "abi lowered
global @imported external size 16, align 4
global @unused external size 4, align 4
global @local external size 4, align 4 = zero
function @read() -> i32 external {
block0:
    v0 = global_addr @imported
    v1 = iconst.i64 12
    v2 = ptr_add v0, v1
    v3 = load.i32 v2, align 4
    v4 = global_addr @local
    v5 = load.i32 v4, align 4
    v6 = iadd.i32 v3, v5
    v7 = call @thunk()
    v8 = iadd.i32 v6, v7
    return v8
}
function @thunk() -> i32 external
";
    let coff = assembly(ir, Target::WindowsGnu);
    for line in [
        "movq\t.refptr.imported(%rip), %",
        "\t.section\t.rdata$.refptr.imported,\"dr\",discard,.refptr.imported\n",
        ".refptr.imported:\n\t.quad\timported\n",
        "local(%rip)",
        "callq\tthunk\n",
    ] {
        assert!(coff.contains(line), "{line}\n{coff}");
    }
    assert!(
        coff.lines()
            .filter(|line| line.contains("imported") && line.contains("(%rip)"))
            .all(|line| line.contains(".refptr.imported(%rip)")),
        "{coff}"
    );
    assert!(!coff.contains("refptr.unused"), "{coff}");
    assert!(!coff.contains("refptr.local"), "{coff}");
    assert!(!coff.contains(".weak"), "{coff}");
    let msvc = assembly(ir, Target::WindowsMsvc);
    assert!(msvc.contains("imported+12(%rip)"), "{msvc}");
    assert!(!msvc.contains("refptr"), "{msvc}");
    let elf = assembly(ir, Target::LinuxGnu);
    assert!(elf.contains("imported@GOTPCREL(%rip)"), "{elf}");
}

#[test]
fn mingw_addresses_hidden_undefined_data_directly() {
    // A hidden or protected declaration names data of this module, never a
    // DLL's, so Clang (`shouldAssumeDSOLocal`) and the LLVM path address it
    // directly; a hidden weak declaration may still be null and keeps its
    // stub.
    let ir = "abi lowered
global @own external size 4, align 4 hidden
global @shared external size 4, align 4 protected
global @maybe weak size 4, align 4 hidden
function @read() -> i32 external {
block0:
    v0 = global_addr @own
    v1 = load.i32 v0, align 4
    v2 = global_addr @shared
    v3 = load.i32 v2, align 4
    v4 = global_addr @maybe
    v5 = load.i32 v4, align 4
    v6 = iadd.i32 v1, v3
    v7 = iadd.i32 v6, v5
    return v7
}
";
    let coff = assembly(ir, Target::WindowsGnu);
    for line in [
        "movl\town(%rip), %",
        "movl\tshared(%rip), %",
        "movq\t.refptr.maybe(%rip), %",
    ] {
        assert!(coff.contains(line), "{line}\n{coff}");
    }
    assert!(!coff.contains("refptr.own"), "{coff}");
    assert!(!coff.contains("refptr.shared"), "{coff}");
}

#[test]
fn symbol_attributes_become_directives() {
    let ir = "abi lowered
global @value external size 4, align 4 hidden section \"mine\" = bytes \"05000000\"
global @other external size 4, align 4 alias @value
global @maybe weak size 4, align 4
constructor @init priority 101
destructor @init priority 65535
function @init() internal align 64 {
block0:
    return
}
function @fini() weak section \"text_fini\" {
block0:
    v0 = global_addr @maybe
    v1 = load.i32 v0, align 4
    v2 = call @missing()
    return
}
function @copy() weak alias @init
function @missing() -> i32 weak
";
    let elf = assembly(ir, Target::LinuxGnu);
    for line in [
        "\t.section\tmine,\"aw\",@progbits\n\t.globl\tvalue\n\t.hidden\tvalue\n",
        "\t.globl\tother\nother = value\n",
        "\t.weak\tcopy\n\t.type\tcopy,@function\ncopy = init\n",
        "\t.weak\tmaybe\n",
        "\t.weak\tmissing\n",
        "\t.p2align\t6, 0x90\n\t.type\tinit,@function\n",
        "\t.section\ttext_fini,\"ax\",@progbits\n\t.weak\tfini\n",
        "\t.section\t.init_array.101,\"aw\",@init_array\n\t.p2align\t3\n\t.quad\tinit\n",
        "\t.section\t.fini_array,\"aw\",@fini_array\n",
        "maybe@GOTPCREL(%rip)",
        "callq\tmissing@PLT",
    ] {
        assert!(elf.contains(line), "{line}\n{elf}");
    }
    let coff = assembly(ir, Target::WindowsGnu);
    for line in [
        "\t.section\t.ctors.65434,\"dw\"\n",
        "\t.section\t.dtors,\"dw\"\n",
        "\t.section\t.rdata$.refptr.maybe,\"dr\",discard,.refptr.maybe\n",
        "movq\t.refptr.maybe(%rip), %",
        "callq\t*.refptr.missing(%rip)",
        "\t.section\ttext_fini,\"xr\"\n",
    ] {
        assert!(coff.contains(line), "{line}\n{coff}");
    }
    assert!(!coff.contains(".hidden"), "{coff}");
    let msvc = assembly(ir, Target::WindowsMsvc);
    assert!(
        msvc.contains("\t.section\t.CRT$XCA00101,\"dr\"\n"),
        "{msvc}"
    );
    assert!(msvc.contains("\t.section\t.CRT$XTX,\"dr\"\n"), "{msvc}");
}

#[test]
fn returns_twice_calls_are_marked_for_the_allocator() {
    // Whether each call in @f, in order, may return twice.
    let marks = |ir: &str| {
        with_allocation(ir, "f", Target::LinuxGnu, |_, func, _| {
            func.blocks
                .iter()
                .flat_map(|block| &block.insts)
                .filter_map(|inst| match *inst {
                    | MInst::Call { returns_twice, .. } => Some(returns_twice),
                    | _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    // The catalog names `setjmp`; `g` is an ordinary function.
    assert_eq!(
        marks(
            "abi lowered\nfunction @setjmp(ptr) -> i32 external\nfunction @g(ptr) -> i32 \
             external\nfunction @f(ptr) -> i32 external {\nblock0(v0: ptr):\n    v1 = call \
             @setjmp(v0)\n    v2 = call @g(v0)\n    v3 = iadd.i32 v1, v2\n    return v3\n}\n"
        ),
        [true, false]
    );
    // An alias of a defined attributed function inherits its contract.
    assert_eq!(
        marks(
            "abi lowered\nfunction @real(ptr) -> i32 external returns_twice {\nblock0(v0: \
             ptr):\n    v1 = iconst.i32 0\n    return v1\n}\nfunction @save(ptr) -> i32 \
             external alias @real\nfunction @f(ptr) -> i32 external {\nblock0(v0: ptr):\n    \
             v1 = call @save(v0)\n    return v1\n}\n"
        ),
        [true]
    );
    // Once a returns-twice address escapes, every indirect call may reach
    // it; before, indirect calls are ordinary.
    let indirect = |escapes: &str| {
        format!(
            "abi lowered\nglobal @save internal size 8, align 8 = bytes \"0000000000000000\" \
             relocs [0: @{escapes}]\nfunction @_setjmp(ptr) -> i32 external\nfunction @g(ptr) -> \
             i32 external\nfunction @f(ptr) -> i32 external {{\nblock0(v0: ptr):\n    v1 = \
             global_addr @save\n    v2 = load.ptr v1, align 8\n    v3 = call_indirect v2(v0) : \
             (ptr) -> i32\n    return v3\n}}\n"
        )
    };
    assert_eq!(marks(&indirect("_setjmp")), [true]);
    assert_eq!(marks(&indirect("g")), [false]);
}

/// A value live across `setjmp` keeps a location no other register shares:
/// here the copy into the loop's parameter, after the call, would
/// otherwise join the two, and the loop's later values would overwrite the
/// one a second return reads again. C99 §7.13.2.1p3.
#[test]
fn values_live_across_returns_twice_calls_are_not_coalesced() {
    let ir = "abi lowered
function @setjmp(ptr) -> i32 external
function @f(ptr, i64) -> i64 external {
block0(v0: ptr, v1: i64):
    v2 = imul.i64 v1, v1
    v3 = call @setjmp(v0)
    jump block1(v2)
block1(v4: i64):
    v5 = iconst.i64 3
    v6 = imul.i64 v4, v5
    v7 = icmp.i64 ult v6, v1
    brif v7, block1(v6), block2
block2:
    return v6
}
";
    with_allocation(ir, "f", Target::LinuxGnu, |_, func, allocation| {
        let entry = &func.blocks[0].insts;
        let call = entry
            .iter()
            .position(|inst| matches!(inst, MInst::Call { .. }))
            .expect("the entry calls");
        let copies: Vec<_> = entry[call..]
            .iter()
            .filter_map(|inst| match *inst {
                | MInst::Mov {
                    width: Width::B64,
                    dst: Reg::Virt(dst),
                    src: Operand::Reg(Reg::Virt(src)),
                } => Some((dst, src)),
                | _ => None,
            })
            .collect();
        assert!(!copies.is_empty(), "no edge copy after the call");
        for (dst, src) in copies {
            assert_ne!(
                allocation.representative(dst),
                allocation.representative(src),
                "the copy {dst:?} <- {src:?} was coalesced"
            );
        }
    });
}

/// GCC's `__builtin_setjmp` and `__builtin_longjmp` in LLVM's sequences:
/// the resume label in word 1, `%eax` 0 now and 1 on resume, and the jump
/// through words 0-2. Every callee-saved register is saved, since a jump
/// changes them all, and a frame addressed from `%rbp` derives it from the
/// frame address there. GNU extension: GCC manual, "Nonlocal Gotos".
#[test]
fn builtin_setjmp_saves_every_callee_saved_register_and_resumes_with_one() {
    let ir = "abi lowered
function @f(ptr, i64) -> i32 external {
block0(v0: ptr, v1: i64):
    v2 = frame_address
    store.ptr v2, v0, align 8
    v3 = stack_save
    v4 = iconst.i64 16
    v5 = ptr_add inbounds v0, v4
    store.ptr v3, v5, align 8
    v6 = sjlj_setjmp v0
    v7 = trunc.i32 v1
    v8 = iadd.i32 v6, v7
    return v8
}
function @g(ptr) external {
block0(v0: ptr):
    sjlj_longjmp v0
    unreachable
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let text = assembly(ir, target);
        let f = function_text(&text, "f");
        let saved = if target == Target::LinuxGnu {
            &["%rbx", "%rbp", "%r12", "%r13", "%r14", "%r15"][..]
        } else {
            &[
                "%rbx", "%rbp", "%rsi", "%rdi", "%r12", "%r13", "%r14", "%r15",
            ][..]
        };
        for register in saved {
            assert!(
                f.contains(&format!("\tpushq\t{register}\n")),
                "{target:?} {register}: {f}"
            );
        }
        if target == Target::WindowsGnu {
            assert!(f.contains("movaps\t%xmm15, "), "{f}");
        }
        let sequence = "\tleaq\t.LSJ0(%rip), %rax\n\tmovq\t%rax, 8(%rdi)\n\txorl\t%eax, \
                        %eax\n\tjmp\t.LSJE0\n.LSJ0:\n\tmovl\t$1, %eax\n.LSJE0:\n";
        assert!(f.contains(sequence), "{target:?}: {f}");
        // The argument lives across the setjmp, so it waits in memory.
        let resume = f.find(".LSJE0:").expect(f);
        assert!(f[resume..].contains("(%rsp)"), "{target:?}: {f}");
        let g = function_text(&text, "g");
        assert!(
            g.contains(
                "\tmovq\t(%rdi), %rbp\n\tmovq\t8(%rdi), %rax\n\tmovq\t16(%rdi), \
                 %rsp\n\tjmpq\t*%rax\n"
            ),
            "{target:?}: {g}"
        );
    }
    // A frame whose `%rsp` moves is addressed from `%rbp`. On System V
    // `%rbp` links the frame and is the frame address the jump restores; on
    // Win64 the resume label derives it from that address.
    let dynamic = ir.replace(
        "    v6 = sjlj_setjmp v0",
        "    v9 = dyn_alloca.i64 v1, align 16\n    v6 = sjlj_setjmp v9",
    );
    for (target, resume) in [
        (Target::LinuxGnu, ".LSJ0:\n\tmovl\t$1, %eax"),
        (
            Target::WindowsGnu,
            ".LSJ0:\n\tleaq\t0(%rbp), %rbp\n\tmovl\t$1, %eax",
        ),
    ] {
        let text = assembly(&dynamic, target);
        let f = function_text(&text, "f");
        assert!(f.contains(resume), "{target:?}: {f}");
    }
}

/// Nothing is coalesced across a `__builtin_setjmp` either: a second
/// return finds every value in its own spill slot.
#[test]
fn values_live_across_builtin_setjmp_are_not_coalesced() {
    let ir = "abi lowered
function @f(ptr, i64) -> i64 external {
block0(v0: ptr, v1: i64):
    v2 = imul.i64 v1, v1
    v3 = sjlj_setjmp v0
    jump block1(v2)
block1(v4: i64):
    v5 = iconst.i64 3
    v6 = imul.i64 v4, v5
    v7 = icmp.i64 ult v6, v1
    brif v7, block1(v6), block2
block2:
    return v6
}
";
    with_allocation(ir, "f", Target::LinuxGnu, |_, func, allocation| {
        let entry = &func.blocks[0].insts;
        let setjmp = entry
            .iter()
            .position(|inst| matches!(inst, MInst::SjljSetjmp { .. }))
            .expect("the entry saves");
        let copies: Vec<_> = entry[setjmp..]
            .iter()
            .filter_map(|inst| match *inst {
                | MInst::Mov {
                    width: Width::B64,
                    dst: Reg::Virt(dst),
                    src: Operand::Reg(Reg::Virt(src)),
                } => Some((dst, src)),
                | _ => None,
            })
            .collect();
        assert!(!copies.is_empty(), "no edge copy after the setjmp");
        for (dst, src) in copies {
            assert_ne!(
                allocation.representative(dst),
                allocation.representative(src),
                "the copy {dst:?} <- {src:?} was coalesced"
            );
        }
    });
}

#[test]
fn unsupported_constructs_are_refused_with_their_function() {
    let message = refusal(
        "abi lowered
function @g(i128) -> i128 external {
block0(v0: i128):
    v1 = bswap.i128 v0
    return v1
}
",
        Target::LinuxGnu,
    );
    assert_eq!(
        message,
        "not yet supported by the native back end: the `bswap` instruction (in @g)"
    );
    let message = refusal(
        "abi lowered
function @w(i128) -> i128 external {
block0(v0: i128):
    return v0
}
",
        Target::WindowsGnu,
    );
    assert_eq!(
        message,
        "not yet supported by the native back end: an i128 passed by value on Win64 (in @w)"
    );
    let message = refusal(
        "function @h(i32) -> i32 external {
block0(v0: i32):
    return v0
}
",
        Target::LinuxGnu,
    );
    assert_eq!(
        message,
        "not yet supported by the native back end: a module not lowered for the ABI"
    );
}

#[test]
fn oversized_byval_arguments_are_refused_before_selection() {
    // A 3 GiB structure copied to the stack for a call, and one received,
    // would need argument offsets beyond 32-bit displacements (#69); the
    // back end refuses them instead of panicking in the copy.
    let message = refusal(
        "abi lowered
function @take(ptr byval(size 3221225472, align 8)) -> i32 external

function @give(ptr) -> i32 external {
block0(v0: ptr):
    v1 = call @take(v0)
    return v1
}
",
        Target::LinuxGnu,
    );
    assert_eq!(
        message,
        "not yet supported by the native back end: 3221225480 bytes of stack arguments (in @give)"
    );
    let message = refusal(
        "abi lowered
function @take(ptr byval(size 3221225472, align 8)) -> i32 external {
block0(v0: ptr):
    v1 = load.i32 v0, align 4
    return v1
}
",
        Target::LinuxGnu,
    );
    assert_eq!(
        message,
        "not yet supported by the native back end: 3221225480 bytes of stack arguments (in @take)"
    );
    // A large structure that still fits is compiled.
    assert!(
        assembly(
            "abi lowered
function @take(ptr byval(size 65536, align 8)) -> i32 external

function @give(ptr) -> i32 external {
block0(v0: ptr):
    v1 = call @take(v0)
    return v1
}
",
            Target::LinuxGnu,
        )
        .contains("rep movsb")
    );
}

#[test]
fn frames_beyond_32_bit_displacements_are_refused() {
    // The local slots and the stack arguments of each call and of the
    // function itself stay within their separate 1 GiB bounds, but the
    // final frame would need offsets beyond signed 32-bit displacements:
    // the outgoing area below 1 GiB of locals (`f`), or a stack parameter
    // after 1 GiB of incoming arguments, above 1 GiB of outgoing ones (`h`).
    for (ir, function) in [
        (
            "abi lowered
function @g(ptr byval(size 1073741816, align 8)) external
function @f() -> i32 external {
    slot0 = stack_slot 1073741824, align 8
block0:
    v0 = stack_addr slot0
    call @g(v0)
    v1 = load.i32 v0, align 4
    return v1
}
",
            "f",
        ),
        (
            "abi lowered
function @g(ptr byval(size 1073741816, align 8)) external
function @h(ptr byval(size 1073741760, align 8), i64, i64, i64, i64, i64, i64, i64) -> i64 \
             external {
    slot0 = stack_slot 4096, align 8
block0(v0: ptr, v1: i64, v2: i64, v3: i64, v4: i64, v5: i64, v6: i64, v7: i64):
    v8 = stack_addr slot0
    call @g(v8)
    return v7
}
",
            "h",
        ),
    ] {
        let message = refusal(ir, Target::LinuxGnu);
        assert!(
            message.starts_with("not yet supported by the native back end: a ")
                && message.ends_with(&format!("-byte stack frame (in @{function})")),
            "{message}"
        );
    }
    // The same frames with half the locals or incoming arguments compile.
    let fitting = "abi lowered
function @g(ptr byval(size 1073741816, align 8)) external
function @f() -> i32 external {
    slot0 = stack_slot 536870912, align 8
block0:
    v0 = stack_addr slot0
    call @g(v0)
    v1 = load.i32 v0, align 4
    return v1
}
";
    assert!(assembly(fitting, Target::LinuxGnu).contains("rep movsb"));
}

#[test]
fn bit_operations_use_baseline_instructions() {
    let text = assembly(
        "abi lowered
function @f(i32, i64, i16) -> i64 external {
block0(v0: i32, v1: i64, v2: i16):
    v3 = clz_defined.i32 v0
    v4 = ctz.i64 v1
    v5 = popcount.i64 v1
    v6 = bswap.i16 v2
    v7 = zext.i64 v3
    v8 = iadd.i64 v7, v4
    v9 = iadd.i64 v8, v5
    v10 = zext.i64 v6
    v11 = iadd.i64 v9, v10
    return v11
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(f.contains("bsrl") && f.contains("cmovel"), "{f}");
    assert!(f.contains("bsfq"), "{f}");
    assert!(!f.contains("popcnt") && !f.contains("lzcnt"), "{f}");
    assert!(f.contains("rolw\t$8, "), "{f}");
}

#[test]
fn floats_use_sse_registers_and_read_only_constants() {
    let ir = "abi lowered
function @f(f64, f32, i64) -> f64 external {
block0(v0: f64, v1: f32, v2: i64):
    v3 = fconst.f64 0x400c000000000000
    v4 = fadd.f64 v0, v3
    v5 = fpext.f64 v1
    v6 = fmul.f64 v4, v5
    v7 = uitofp.f64 v2
    v8 = fdiv.f64 v6, v7
    v9 = fcmp.f64 oeq v8, v0
    v10 = fneg.f64 v8
    v11 = select.f64 v9, v8, v10
    return v11
}
";
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("addsd\t.LCPI0_"),
        "a constant operand is read from memory:\n{f}"
    );
    assert!(f.contains("cvtss2sd"), "{f}");
    assert!(f.contains("cvtsi2sdq"), "{f}");
    assert!(f.contains("ucomisd"), "{f}");
    assert!(f.contains("setnp"), "oeq tests parity too:\n{f}");
    assert!(
        f.contains("xorps\t.LCPI0_"),
        "fneg flips the sign bit:\n{f}"
    );
    assert!(
        f.contains("cmov"),
        "a float select picks in general registers:\n{f}"
    );
    assert!(
        text.contains(".LCPI0_0:\n\t.quad\t0x400c000000000000"),
        "{text}"
    );
}

#[test]
fn win64_saves_the_sse_registers_it_keeps_across_calls() {
    let ir = "abi lowered
function @g() external
function @f(f64) -> f64 external {
block0(v0: f64):
    call @g()
    v1 = fadd.f64 v0, v0
    return v1
}
";
    let text = assembly(ir, Target::WindowsGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("movaps\t%xmm6, ") && f.contains(".seh_savexmm %xmm6"),
        "{f}"
    );
    assert!(f.contains("), %xmm6"), "the epilogue restores it:\n{f}");
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(
        !f.contains("movaps\t%xmm6, "),
        "System V has no callee-saved SSE register:\n{f}"
    );
}

#[test]
fn dynamic_allocation_keeps_a_frame_pointer() {
    let ir = "abi lowered
function @g(ptr) external
function @f(i64) external {
    slot0 = stack_slot 8, align 8
block0(v0: i64):
    v1 = stack_save
    v2 = dyn_alloca.i64 v0, align 32
    call @g(v2)
    v3 = stack_addr slot0
    store.i64 v0, v3, align 8
    stack_restore v1
    return
}
";
    let text = assembly(ir, Target::WindowsGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("movq\t%rsp, %rbp\n\t.seh_setframe %rbp, 0"),
        "{f}"
    );
    assert!(
        f.contains("callq\t___chkstk_ms\n\tsubq\t"),
        "dynamic pages are probed:\n{f}"
    );
    // The block starts 16-byte aligned above the outgoing arguments (32
    // bytes of home area here); the address rounds up into its 16 spare
    // bytes, never down below it. The `lea` of the block's start and the
    // `add` of 16 combine.
    let round_up = f.find("leaq\t48(%rsp), %").expect(f);
    assert!(f[round_up..].contains("andq\t$-32, "), "{f}");
    assert!(
        f.contains("(%rbp)"),
        "the fixed frame is addressed from %rbp:\n{f}"
    );
    assert!(f.contains("leaq\t") && f.contains("(%rbp), %rsp\n"), "{f}");
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains(".cfi_def_cfa_register %rbp"), "{f}");
    assert!(!f.contains("chkstk"), "{f}");
}

#[test]
fn dynamic_allocation_in_a_leaf_keeps_the_stack_aligned() {
    // No call, no 16-byte slot: only the dynamic block needs `%rsp`
    // aligned, which with `%rbp` pushed takes 8 bytes of padding.
    let ir = "abi lowered
function @f(i64) -> i64 external {
    slot0 = stack_slot 8, align 8
block0(v0: i64):
    v1 = stack_addr slot0
    store.i64 v0, v1, align 8
    v2 = dyn_alloca.i64 v0, align 16
    v3 = ptrtoint.i64 v2
    return v3
}
";
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains("pushq\t%rbp\n"), "{f}");
    assert!(f.contains("subq\t$16, %rsp\n"), "{f}");
}

/// Six values live across a call: with `%rbp` free, one of them takes it.
const SIX_ACROSS_A_CALL: &str = "abi lowered
function @g(ptr) external
function @f(i64, i64, i64, i64, i64, i64) -> i64 external {
    slot0 = stack_slot 8, align 8
block0(v0: i64, v1: i64, v2: i64, v3: i64, v4: i64, v5: i64):
    v6 = stack_addr slot0
    store.i64 v0, v6, align 8
    call @g(v6)
    v7 = iadd.i64 v0, v1
    v8 = iadd.i64 v7, v2
    v9 = iadd.i64 v8, v3
    v10 = iadd.i64 v9, v4
    v11 = iadd.i64 v10, v5
    return v11
}
";

/// `-fno-omit-frame-pointer` on System V: `%rbp` is pushed first and set
/// to its own slot, so it holds the caller's frame pointer as GCC's and
/// Clang's prologues leave it, the CFA is addressed from it, and no value
/// takes it. GCC manual, "Optimize Options", `-fomit-frame-pointer`.
#[test]
fn kept_frame_pointers_link_each_frame_to_its_caller() {
    let plain = assembly(SIX_ACROSS_A_CALL, Target::LinuxGnu);
    assert!(
        function_text(&plain, "f").matches("%rbp").count() > 3,
        "%rbp is allocatable without a frame pointer:\n{plain}"
    );
    let text = framed_assembly(SIX_ACROSS_A_CALL, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(
        f.starts_with(
            "\nf:\n\t.cfi_startproc\n\tpushq\t%rbp\n\t.cfi_def_cfa_offset 16\n\t.cfi_offset %rbp, \
             -16\n\tmovq\t%rsp, %rbp\n\t.cfi_def_cfa_register %rbp\n\tpushq\t%rbx\n\t.cfi_offset \
             %rbx, -24\n"
        ),
        "{f}"
    );
    // Pushed, described, set, popped: nothing else names it.
    assert_eq!(f.matches("%rbp").count(), 5, "{f}");
    assert_eq!(f.matches(".cfi_def_cfa_offset").count(), 1, "{f}");
    assert!(
        f.contains("\tpopq\t%rbx\n\tpopq\t%rbp\n\t.cfi_def_cfa %rsp, 8\n\tretq\n"),
        "{f}"
    );
}

/// A System V function that takes its frame address links its frame to its
/// caller's without `-fno-omit-frame-pointer`, as GCC's and Clang's do at
/// every optimization level, so `__builtin_frame_address (1)` and the outer
/// levels walk the chain through it; no value takes `%rbp`. Win64 frames,
/// whose frame address is the establisher frame, stay as they were. GNU
/// extension: GCC manual, "Return Address".
#[test]
fn a_frame_address_links_the_frame_without_kept_frame_pointers() {
    let ir = SIX_ACROSS_A_CALL.replace(
        "    v7 = iadd.i64 v0, v1\n",
        "    v12 = frame_address\n    call @g(v12)\n    v7 = iadd.i64 v0, v1\n",
    );
    let text = assembly(&ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(
        f.starts_with(
            "\nf:\n\t.cfi_startproc\n\tpushq\t%rbp\n\t.cfi_def_cfa_offset 16\n\t.cfi_offset %rbp, \
             -16\n\tmovq\t%rsp, %rbp\n\t.cfi_def_cfa_register %rbp\n"
        ),
        "{f}"
    );
    // Pushed, described, set, popped: nothing else names it.
    assert_eq!(f.matches("%rbp").count(), 5, "{f}");
    for target in [Target::WindowsMsvc, Target::WindowsGnu] {
        let f = assembly(&ir, target);
        assert!(!f.contains("movq\t%rsp, %rbp"), "{target:?}: {f}");
    }
}

/// A leaf keeps its frame pointer and its frame in the red zone below
/// `%rsp`, as GCC's leaves do; the frame address is `%rbp` itself.
#[test]
fn a_kept_frame_pointer_leaves_a_leaf_in_the_red_zone() {
    let text = framed_assembly(
        "abi lowered
function @f(i64) -> ptr external {
    slot0 = stack_slot 8, align 8
block0(v0: i64):
    v1 = stack_addr slot0
    store.i64 volatile v0, v1, align 8
    v2 = frame_address
    return v2
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(f.contains("\tpushq\t%rbp\n"), "{f}");
    assert!(f.contains("\tmovq\t%rsp, %rbp\n"), "{f}");
    assert!(!f.contains("subq"), "{f}");
    assert!(f.contains(", -8(%rsp)\n"), "{f}");
    assert!(f.contains("\tleaq\t0(%rsp), %rax\n"), "{f}");
}

/// A moving stack addresses its fixed frame below the linked `%rbp`: the
/// frame address is `%rbp`, the return address the word above it, and the
/// epilogue finds the other pushes from it.
#[test]
fn a_moving_stack_addresses_its_frame_below_the_linked_frame_pointer() {
    let ir = "abi lowered
function @g(ptr, ptr, ptr) external
function @f(i64) external {
    slot0 = stack_slot 8, align 8
block0(v0: i64):
    v1 = dyn_alloca.i64 v0, align 16
    v2 = stack_addr slot0
    store.i64 v0, v2, align 8
    v3 = frame_address
    v4 = return_address
    call @g(v1, v3, v4)
    v5 = load.i64 v2, align 8
    call @g(v1, v2, v1)
    return
}
";
    for text in [
        assembly(ir, Target::LinuxGnu),
        framed_assembly(ir, Target::LinuxGnu),
    ] {
        let f = function_text(&text, "f");
        assert!(
            f.starts_with("\nf:\n\t.cfi_startproc\n\tpushq\t%rbp\n\t.cfi_def_cfa_offset 16\n"),
            "{f}"
        );
        assert!(f.contains("\tleaq\t0(%rbp), %rsi\n"), "{f}");
        assert!(f.contains("\tmovq\t8(%rbp), %rdx\n"), "{f}");
        assert!(f.contains(", -"), "the slot lies below %rbp:\n{f}");
        assert!(
            f.contains(
                "\tleaq\t-8(%rbp), %rsp\n\tpopq\t%rbx\n\tpopq\t%rbp\n\t.cfi_def_cfa %rsp, 8\n"
            ),
            "{f}"
        );
    }
}

/// Win64 keeps its own frame pointer, the establisher frame its unwind
/// information names, under `-fno-omit-frame-pointer` too.
#[test]
fn win64_kept_frame_pointers_name_the_establisher_frame() {
    let text = framed_assembly(SIX_ACROSS_A_CALL, Target::WindowsGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("\tmovq\t%rsp, %rbp\n\t.seh_setframe %rbp, 0\n\t.seh_endprologue\n"),
        "{f}"
    );
    assert!(f.contains("(%rbp), %rsp\n"), "{f}");
}

#[test]
fn int128_values_use_register_pairs() {
    let ir = "abi lowered
function @f(i128, i128) -> i128 external {
block0(v0: i128, v1: i128):
    v2 = iadd.i128 v0, v1
    v3 = imul.i128 v2, v0
    v4 = icmp.i128 slt v3, v1
    v5 = select.i128 v4, v3, v1
    v6 = udiv.i128 v5, v0
    return v6
}
";
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(f.contains("adcq"), "{f}");
    assert!(f.contains("mulq"), "{f}");
    assert!(f.contains("sbbq"), "{f}");
    assert!(f.contains("callq\t__udivti3@PLT"), "{f}");
}

/// A defined, a zeroed and a declared thread-local global.
const THREAD_LOCALS: &str = "abi lowered
global @seed external thread_local size 4, align 4 = bytes \"07000000\"
global @zeroed internal thread_local size 8, align 8 = zero
global @shared external thread_local size 4, align 4
function @f() -> i32 external {
block0:
    v0 = global_addr @seed
    v1 = load.i32 v0, align 4
    v2 = global_addr @zeroed
    v3 = load.i64 v2, align 8
    v4 = trunc.i32 v3
    v5 = global_addr @shared
    v6 = load.i32 v5, align 4
    v7 = iadd.i32 v1, v4
    v8 = iadd.i32 v7, v6
    return v8
}
";

#[test]
fn elf_thread_locals_use_local_exec_for_definitions_and_initial_exec_otherwise() {
    let text = assembly(THREAD_LOCALS, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert_eq!(f.matches("movq\t%fs:0, ").count(), 3, "{f}");
    assert!(f.contains("leaq\tseed@TPOFF(%"), "{f}");
    assert!(f.contains("leaq\tzeroed@TPOFF(%"), "{f}");
    assert!(f.contains("addq\tshared@GOTTPOFF(%rip), %"), "{f}");
    assert!(
        text.contains(".section\t.tdata,\"awT\",@progbits"),
        "{text}"
    );
    assert!(text.contains(".section\t.tbss,\"awT\",@nobits"), "{text}");
}

/// `-fPIC` code options with the `-ftls-model` `tls_model`.
fn pic(tls_model: TlsModel) -> CodeOptions {
    CodeOptions {
        relocation: Relocation::parse("-fPIC"),
        tls_model,
        ..CodeOptions::default()
    }
}

#[test]
fn shared_library_thread_locals_call_tls_get_addr() {
    let text = assembly_with(
        THREAD_LOCALS,
        Target::LinuxGnu,
        pic(TlsModel::GlobalDynamic),
    );
    let f = function_text(&text, "f");
    // The exported definition and the declaration may be another module's:
    // general-dynamic, padded to the bytes the linker rewrites.
    for symbol in ["seed", "shared"] {
        let lea = format!("\tdata16\n\tleaq\t{symbol}@TLSGD(%rip), %rdi\n");
        let sequence = format!("{lea}\tdata16\n\tdata16\n\trex64\n\tcallq\t__tls_get_addr@PLT\n");
        assert!(f.contains(&sequence), "{sequence}\n{f}");
    }
    // The internal one is the module's own: local-dynamic.
    assert!(
        f.contains("\tleaq\tzeroed@TLSLD(%rip), %rdi\n\tcallq\t__tls_get_addr@PLT\n"),
        "{f}"
    );
    assert!(f.contains("leaq\tzeroed@DTPOFF(%"), "{f}");
    assert!(!f.contains("%fs:0"), "{f}");
    // A static model named by `-ftls-model` wins, as in GCC and Clang.
    let initial = assembly_with(THREAD_LOCALS, Target::LinuxGnu, pic(TlsModel::InitialExec));
    let f = function_text(&initial, "f");
    assert_eq!(f.matches("@GOTTPOFF(%rip), %").count(), 3, "{f}");
    assert!(!f.contains("__tls_get_addr"), "{f}");
    // A local-dynamic request reaches a preemptible symbol general-dynamic.
    let local = assembly_with(THREAD_LOCALS, Target::LinuxGnu, pic(TlsModel::LocalDynamic));
    let f = function_text(&local, "f");
    assert!(f.contains("seed@TLSGD(%rip)"), "{f}");
    assert!(f.contains("zeroed@TLSLD(%rip)"), "{f}");
}

/// Definitions of each linkage and visibility, a declaration, and calls
/// and address uses of each.
const PREEMPTION: &str = "abi lowered
global @exported external size 4, align 4 = bytes \"01000000\"
global @internal internal size 4, align 4 = bytes \"02000000\"
global @hidden external size 4, align 4 hidden = bytes \"03000000\"
global @protected external size 4, align 4 protected = bytes \"04000000\"
global @weak weak size 4, align 4 = bytes \"05000000\"
global @declared external size 4, align 4
function @exported_fn() external {
block0:
    return
}
function @internal_fn() internal noinline {
block0:
    return
}
function @hidden_fn() external hidden {
block0:
    return
}
function @declared_fn() external
function @f() -> ptr external {
block0:
    v0 = global_addr @exported
    v1 = load.i32 v0, align 4
    v2 = global_addr @internal
    store.i32 v1, v2, align 4
    v3 = global_addr @hidden
    store.i32 v1, v3, align 4
    v4 = global_addr @protected
    store.i32 v1, v4, align 4
    v5 = global_addr @weak
    store.i32 v1, v5, align 4
    v6 = global_addr @declared
    store.i32 v1, v6, align 4
    call @exported_fn()
    call @internal_fn()
    call @hidden_fn()
    call @declared_fn()
    v7 = func_addr @exported_fn
    store.ptr v7, v2, align 8
    v8 = func_addr @hidden_fn
    return v8
}
";

#[test]
fn shared_library_code_reaches_preemptible_symbols_through_the_got_and_plt() {
    let text = assembly_with(PREEMPTION, Target::LinuxGnu, pic(TlsModel::GlobalDynamic));
    let f = function_text(&text, "f");
    for line in [
        "movq\texported@GOTPCREL(%rip), %",
        "movq\tweak@GOTPCREL(%rip), %",
        "movq\tdeclared@GOTPCREL(%rip), %",
        "internal(%rip)",
        "hidden(%rip)",
        "protected(%rip)",
        "callq\texported_fn@PLT\n",
        "callq\tinternal_fn\n",
        "callq\thidden_fn\n",
        "callq\tdeclared_fn@PLT\n",
        "movq\texported_fn@GOTPCREL(%rip), %",
        "leaq\thidden_fn(%rip), %",
    ] {
        assert!(f.contains(line), "{line}\n{f}");
    }
    for line in [
        "\texported(%rip)",
        "\tweak(%rip)",
        "internal@GOTPCREL",
        "hidden@GOTPCREL",
        "protected@GOTPCREL",
    ] {
        assert!(!f.contains(line), "{line}\n{f}");
    }
    // An executable's definitions come first in symbol lookup, so the
    // default position-independent executable reaches every definition
    // directly and only the declarations through the GOT and PLT.
    let executable = assembly(PREEMPTION, Target::LinuxGnu);
    let f = function_text(&executable, "f");
    assert_eq!(f.matches("@GOTPCREL(%rip)").count(), 1, "{f}");
    assert!(f.contains("declared@GOTPCREL(%rip)"), "{f}");
    assert!(f.contains("callq\texported_fn\n"), "{f}");
    assert!(f.contains("callq\tdeclared_fn@PLT\n"), "{f}");
}

#[test]
fn elf_comdat_zero_objects_have_contents_only_when_read_only() {
    // A COMDAT copy of a constant zero object (`__declspec(selectany) const
    // int k = 0;`) lives in `.rodata`, which has file contents, as Clang
    // writes it; only the zero-filled `.bss` and `.tbss` copies are nobits.
    let ir = "abi lowered
global @k selectany constant size 4, align 4 = zero
global @z selectany size 4, align 4 = zero
global @t selectany thread_local size 4, align 4 = zero
";
    let text = assembly(ir, Target::LinuxGnu);
    for line in [
        "\t.section\t.rodata.k,\"aG\",@progbits,k,comdat\n",
        "\t.section\t.bss.z,\"awG\",@nobits,z,comdat\n",
        "\t.section\t.tbss.t,\"awTG\",@nobits,t,comdat\n",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
}

#[test]
fn windows_thread_locals_index_the_tls_array() {
    let text = assembly(THREAD_LOCALS, Target::WindowsGnu);
    let f = function_text(&text, "f");
    assert_eq!(f.matches("movl\t_tls_index(%rip), ").count(), 3, "{f}");
    assert_eq!(f.matches("movq\t%gs:88, ").count(), 3, "{f}");
    assert!(f.contains("leaq\tseed@SECREL32(%"), "{f}");
    assert!(f.contains("leaq\tshared@SECREL32(%"), "{f}");
    assert_eq!(text.matches(".section\t.tls$,\"dw\"").count(), 2, "{text}");
}

#[test]
fn block_labels_name_landing_blocks_and_fill_label_tables() {
    let text = assembly(
        "abi lowered
global @table internal constant size 12, align 8 = bytes \"000000000000000000000000\" relocs [0: \
         blockaddress(@f, label0) + 2, 8: labeldiff.i32(@f, label1, label0)]
function @f(ptr, i32) -> i32 external {
    label0 = block_label block1
    label1 = block_label block2
    label2 = block_label block3
block0(v0: ptr, v1: i32):
    indirect_br v0, [block1(v1), block2]
block1(v2: i32):
    return v2
block2:
    v3 = block_addr label1
    v4 = iconst.i32 4
    indirect_br v3, [block1(v4), block2]
block3:
    unreachable
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert_eq!(f.matches("\tjmpq\t*%").count(), 2, "{f}");
    assert!(f.contains("leaq\t.LBA0_1(%rip), %"), "{f}");
    for label in [".LBA0_0:", ".LBA0_1:", ".LBA0_2:"] {
        assert_eq!(f.matches(label).count(), 1, "{label}\n{f}");
    }
    // The parameter of block1 arrives through a landing block, so label 0
    // is not at the block a direct branch would enter.
    let landing = f.find(".LBA0_0:").unwrap();
    assert!(f[landing..].contains("\tjmp\t"), "{f}");
    assert!(text.contains("\t.quad\t.LBA0_0+2\n"), "{text}");
    assert!(text.contains("\t.long\t.LBA0_1-.LBA0_0\n"), "{text}");
}

/// The instructions from the previous call (or the function's start) up to
/// and including the call of `callee`: where its arguments are placed.
fn call_setup<'a>(function: &'a str, callee: &str) -> &'a str {
    let end = function
        .find(&format!("callq\t{callee}"))
        .unwrap_or_else(|| panic!("no call of {callee} in\n{function}"));
    let start = function[..end].rfind("callq").map_or(0, |start| start + 5);
    &function[start..end + 6 + callee.len()]
}

/// `long double` arithmetic, comparisons and conversions on System V: the
/// operands pushed from memory, the results popped, the integer
/// conversion under a truncating control word, and the result returned in
/// `%st0`, as Clang's code does.
#[test]
fn long_double_uses_x87_memory_sequences() {
    let ir = "abi lowered
function @f(f80, f80, ptr) -> f80 external {
block0(v0: f80, v1: f80, v2: ptr):
    v3 = fadd.f80 v0, v1
    v4 = fcmp.f80 olt v3, v1
    v5 = zext.i32 v4
    store.i32 v5, v2, align 4
    v6 = fptosi.i64 v3
    v7 = iconst.i64 4
    v8 = ptr_add v2, v7
    store.i64 v6, v8, align 8
    v9 = fneg.f80 v3
    return v9
}
";
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    for expected in [
        "fadd\t%st(1), %st",
        "fucomip\t%st(1), %st",
        "fstp\t%st(0)",
        "fnstcw",
        "fldcw",
        "fistpll",
        "xorl\t$32768",
    ] {
        assert!(f.contains(expected), "{expected}:\n{f}");
    }
    // The two arguments come from their 16-byte stack slots.
    assert!(f.contains("8(%rsp)") || f.contains("(%rsp)"), "{f}");
    // The result is pushed last and left on the x87 stack.
    let last_push = f.rfind("fldt").unwrap();
    let last_pop = f.rfind("fstp").unwrap();
    assert!(last_pop < last_push, "{f}");
    assert!(f[last_push..].contains("retq"), "{f}");
}

/// Win64 passes `long double` by reference and returns it through a
/// hidden pointer in `%rcx`, returned in `%rax`, as `clang
/// --target=x86_64-w64-windows-gnu -S` writes `long double f(long double a,
/// long double b)`: `movq %rcx, %rax; fldt (%rdx); fldt (%r8); ...; fstpt
/// (%rcx)`. A caller passes the addresses of copies and of the result area.
#[test]
fn win64_passes_long_double_by_reference() {
    let ir = "abi lowered
function @f(f80, f80) -> f80 external {
block0(v0: f80, v1: f80):
    v2 = fadd.f80 v0, v1
    return v2
}
function @g() -> f80 external {
block0:
    v0 = fconst.f80 0x3FFF8000000000000000
    v1 = fconst.f80 0x40008000000000000000
    v2 = call @f(v0, v1)
    v3 = fmul.f80 v2, v2
    return v3
}
";
    let text = assembly(ir, Target::WindowsGnu);
    let f = function_text(&text, "f");
    for expected in [
        "(%rdx)",
        "8(%rdx)",
        "(%r8)",
        "8(%r8)",
        "movq\t%rcx, %rax",
        "fldt",
    ] {
        assert!(f.contains(expected), "{expected}:\n{f}");
    }
    assert!(f.contains("movw\t") && f.contains(", 8(%rcx)"), "{f}");
    let g = function_text(&text, "g");
    let setup = call_setup(g, "f");
    for register in ["%rcx", "%rdx", "%r8"] {
        assert!(
            setup.contains("leaq\t") && setup.contains(&format!(", {register}\n")),
            "{register}:\n{g}"
        );
    }
    assert!(
        g.contains("movq\t%rcx, %rax") || g.contains(", %rax\n"),
        "{g}"
    );
}

/// Conversions between `i128` and `f64` call the runtime as Clang does:
/// `__floattidf` and `__fixunsdfti` take the `i128` in `%rsi:%rdi` and
/// return it in `%rdx:%rax` on System V; on Win64 the `i128` argument is a
/// pointer to a copy in `%rcx` and the result comes back in `%xmm0`, as
/// `clang --target=x86_64-w64-windows-gnu -S` calls them.
#[test]
fn int128_float_conversions_call_the_runtime() {
    let ir = "abi lowered
function @to_float(ptr) -> f64 external {
block0(v0: ptr):
    v1 = load.i128 v0, align 16
    v2 = sitofp.f64 v1
    return v2
}
function @to_int(f32, ptr) external {
block0(v0: f32, v1: ptr):
    v2 = fptoui.i128 v0
    store.i128 v2, v1, align 16
    return
}
";
    let text = assembly(ir, Target::LinuxGnu);
    let to_float = function_text(&text, "to_float");
    assert!(to_float.contains("callq\t__floattidf@PLT"), "{to_float}");
    let setup = call_setup(to_float, "__floattidf");
    assert!(
        setup.contains(", %rdi\n") && setup.contains(", %rsi\n"),
        "{to_float}"
    );
    let to_int = function_text(&text, "to_int");
    assert!(to_int.contains("callq\t__fixunssfti@PLT"), "{to_int}");
    assert!(
        to_int.contains("%rax, (%") && to_int.contains("%rdx, 8(%"),
        "{to_int}"
    );
    let text = assembly(ir, Target::WindowsGnu);
    let to_float = function_text(&text, "to_float");
    let setup = call_setup(to_float, "__floattidf");
    assert!(
        setup.contains("leaq\t") && setup.contains(", %rcx\n"),
        "{to_float}"
    );
    let to_int = function_text(&text, "to_int");
    assert!(to_int.contains("callq\t__fixunssfti"), "{to_int}");
    assert!(to_int.contains("movups\t%xmm0, "), "{to_int}");
}

/// `f128` operations call the soft-float routines: on System V with the
/// operands in whole SSE registers and the result in `%xmm0`; on Win64 as
/// `clang --target=x86_64-w64-windows-gnu -S` calls `__addtf3`, with the
/// result area's address in `%rcx` and the operands' addresses in `%rdx`
/// and `%r8`.
#[test]
fn quad_operations_call_soft_float_routines() {
    let ir = "abi lowered
function @f(ptr) -> i32 external {
block0(v0: ptr):
    v1 = load.f128 v0, align 16
    v2 = iconst.i64 16
    v3 = ptr_add v0, v2
    v4 = load.f128 v3, align 16
    v5 = fadd.f128 v1, v4
    store.f128 v5, v0, align 16
    v6 = fcmp.f128 ueq v1, v4
    v7 = zext.i32 v6
    return v7
}
";
    let text = assembly(ir, Target::LinuxGnu);
    let f = function_text(&text, "f");
    let setup = call_setup(f, "__addtf3@PLT");
    assert!(
        setup.contains(", %xmm0\n") && setup.contains(", %xmm1\n"),
        "{f}"
    );
    assert!(f.contains("movups\t%xmm0, "), "{f}");
    assert!(
        f.contains("callq\t__eqtf2@PLT") && f.contains("callq\t__unordtf2@PLT"),
        "{f}"
    );
    let text = assembly(ir, Target::WindowsGnu);
    let f = function_text(&text, "f");
    let setup = call_setup(f, "__addtf3");
    for register in ["%rcx", "%rdx", "%r8"] {
        assert!(
            setup.contains(&format!(", {register}\n")),
            "{register}:\n{f}"
        );
    }
    assert!(setup.matches("leaq").count() >= 3, "{f}");
    let compare = call_setup(f, "__eqtf2");
    assert!(
        compare.contains(", %rcx\n") && compare.contains(", %rdx\n"),
        "{f}"
    );
}

/// A 32-byte vector argument travels in the next YMM register, around the
/// scalar arguments: the callee stores each to a fresh copy aligned to 32
/// and then clears the upper halves, and the caller loads them from their
/// copies last before the call. A whole result comes back in `%ymm0`, or
/// `%ymm0` and `%ymm1` for 64 bytes: the callee loads it last before `ret`,
/// and the caller stores it right after the call, then clears the upper
/// halves. As `clang -mavx2 -S` passes and returns `__m256` (System V AMD64
/// psABI §3.2.3).
#[test]
fn vectors_travel_whole_in_ymm_registers() {
    let ir = "abi lowered
function @add(ptr registers(f128, f128, offset 16, whole 32, align 32), ptr vector_register(size \
              32, align 32, vector, wide), i32, ptr vector_register(size 32, align 32, vector, \
              wide)) external {
block0(v0: ptr, v1: ptr, v2: i32, v3: ptr):
    v4 = load.i64 v1, align 8
    v5 = load.i64 v3, align 8
    v6 = iadd.i64 v4, v5
    v7 = sext.i64 v2
    v8 = iadd.i64 v6, v7
    store.i64 v8, v0, align 8
    return
}

function @wide(ptr registers(f128, f128, offset 16, whole 64, align 64)) external {
block0(v0: ptr):
    v1 = iconst.i64 7
    v2 = iconst.i64 48
    v3 = ptr_add v0, v2
    store.i64 v1, v3, align 8
    return
}

function @caller() -> i64 external {
    slot0 = stack_slot 32, align 32
    slot1 = stack_slot 32, align 32
    slot2 = stack_slot 64, align 64
block0:
    v0 = stack_addr slot0
    v1 = stack_addr slot1
    v2 = iconst.i64 3
    store.i64 v2, v0, align 8
    v3 = iconst.i32 5
    call @add(v1, v0, v3, v0)
    v4 = stack_addr slot2
    call @wide(v4)
    v5 = load.i64 v1, align 8
    v6 = iconst.i64 48
    v7 = ptr_add v4, v6
    v8 = load.i64 v7, align 8
    v9 = iadd.i64 v5, v8
    return v9
}
";
    let text = with_avx(ir, Target::LinuxGnu);
    let add = function_text(&text, "add");
    let first = add
        .find("vmovups\t%ymm0, (")
        .unwrap_or_else(|| panic!("{add}"));
    let second = add
        .find("vmovups\t%ymm1, (")
        .unwrap_or_else(|| panic!("{add}"));
    let clear = add.find("vzeroupper").unwrap_or_else(|| panic!("{add}"));
    assert!(first < clear && second < clear, "{add}");
    assert_eq!(add.matches("vzeroupper").count(), 1, "{add}");
    assert!(add.contains("andq\t$-32, "), "{add}");
    let result = add.rfind(", %ymm0\n").unwrap_or_else(|| panic!("{add}"));
    assert!(add[result..].find("retq").is_some(), "{add}");
    assert!(add[result..].find("vzeroupper").is_none(), "{add}");
    let wide = function_text(&text, "wide");
    let low = wide.find(", %ymm0\n").unwrap_or_else(|| panic!("{wide}"));
    let high = wide.find("), %ymm1\n").unwrap_or_else(|| panic!("{wide}"));
    assert!(low < high && !wide.contains("vzeroupper"), "{wide}");
    let caller = function_text(&text, "caller");
    let setup = call_setup(caller, "add");
    let loads = setup
        .find(", %ymm0\n")
        .unwrap_or_else(|| panic!("{caller}"));
    assert!(setup[loads..].contains(", %ymm1\n"), "{caller}");
    assert!(setup[..loads].contains("$5, %rdi\n"), "{caller}");
    for (callee, stores) in [("add", 1), ("wide", 2)] {
        let after = &caller[caller
            .find(&format!("callq\t{callee}"))
            .unwrap_or_else(|| panic!("{caller}"))..];
        let clear = after
            .find("vzeroupper")
            .unwrap_or_else(|| panic!("{caller}"));
        let stored = after[..clear].matches("vmovups\t%ymm").count();
        assert_eq!(stored, stores, "{callee}:\n{caller}");
    }
    // Without AVX a whole result is `%xmm0` to `%xmm3`, as LLVM legalizes
    // the 64-byte vector Clang returns, with no upper halves to clear.
    let text = assembly(ir, Target::LinuxGnu);
    let wide = function_text(&text, "wide");
    for (register, offset) in [
        ("%xmm0", ""),
        ("%xmm1", "16"),
        ("%xmm2", "32"),
        ("%xmm3", "48"),
    ] {
        assert!(
            wide.contains(&format!("movups\t{offset}("))
                && wide.contains(&format!(", {register}\n")),
            "{register}:\n{wide}"
        );
    }
    assert!(
        !wide.contains("%ymm") && !wide.contains("vzeroupper"),
        "{wide}"
    );
    // Win64 returns a whole vector in the same registers.
    let text = with_avx(
        "abi lowered
function @wide(ptr registers(f128, f128, offset 16, whole 32, align 32)) external {
block0(v0: ptr):
    v1 = iconst.i64 7
    store.i64 v1, v0, align 8
    return
}
",
        Target::WindowsGnu,
    );
    let wide = function_text(&text, "wide");
    assert!(
        wide.contains(", %ymm0\n") && !wide.contains("vzeroupper"),
        "{wide}"
    );
}

/// [`assembly`] for a processor with AVX2.
fn with_avx(ir: &str, target: Target) -> String {
    let code = CodeOptions {
        x86_features: crate::target::X86Features::from_options(&["-mavx2"].into_iter(), true),
        ..CodeOptions::default()
    };
    assembly_with(ir, target, code)
}

/// A stack object aligned above the stack's 16 bytes gets spare room and
/// an address rounded up at run time, in place of a refusal.
#[test]
fn over_aligned_slots_round_their_address_up() {
    let ir = "abi lowered
function @f(i32) -> i32 external {
    slot0 = stack_slot 40, align 64
block0(v0: i32):
    v1 = stack_addr slot0
    v2 = iconst.i64 8
    v3 = ptr_add v1, v2
    store.i32 v0, v3, align 8
    v4 = load.i32 v3, align 8
    return v4
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let text = assembly(ir, target);
        let f = function_text(&text, "f");
        // The slot's address plus 63, in one `lea`, then rounded down.
        assert!(
            f.contains("63(%rsp), ") && f.contains("andq\t$-64, "),
            "{f}"
        );
        // 40 bytes and 48 spare, after the 16-byte-aligned frame.
        assert!(
            f.contains("subq\t$88, %rsp") || f.contains("subq\t$96, %rsp"),
            "{f}"
        );
    }
}

/// Unsigned 64-bit conversions compare with 2^63 and pick the adjustment
/// before their only truncating conversion, so that an in-range value is
/// never converted out of the signed range, which raises "invalid" (C99
/// §F.4p1). The `long double` one matches Clang's `fcmov` sequence and
/// leaves the x87 stack as it found it.
#[test]
fn unsigned_conversions_compare_before_their_only_conversion() {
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
function @from_float(f32) -> i64 external {
block0(v0: f32):
    v1 = fptoui.i64 v0
    return v1
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let text = assembly(ir, target);
        let wide = function_text(&text, "from_wide");
        assert_eq!(wide.matches("fistpll").count(), 1, "{target:?}:\n{wide}");
        let compare = wide.find("fucomip").expect("a comparison");
        let pick = wide.find("cmovbeq").expect("a pick of the adjustment");
        let convert = wide.find("fistpll").unwrap();
        assert!(compare < pick && pick < convert, "{target:?}:\n{wide}");
        assert!(
            wide[pick..convert].contains("fildll") && wide[pick..convert].contains("fadd"),
            "the adjustment is added before converting, {target:?}:\n{wide}"
        );
        assert!(wide[convert..].contains("xorq"), "{target:?}:\n{wide}");
        let pushes = wide.matches("\tfldt\t").count() + wide.matches("\tfildll\t").count();
        let pops = wide.matches("\tfucomip\t").count()
            + wide.matches("\tfistpll\t").count()
            + wide.matches("\tfstp\t%st(0)").count();
        assert_eq!(pushes, 3, "{target:?}:\n{wide}");
        assert_eq!(pops, pushes, "{target:?}:\n{wide}");
        for (name, conversion, comparison, adjustment) in [
            ("from_double", "cvttsd2si", "ucomisd", "cvtsi2sdq"),
            ("from_float", "cvttss2si", "ucomiss", "cvtsi2ssq"),
        ] {
            let f = function_text(&text, name);
            assert_eq!(f.matches(conversion).count(), 1, "{target:?}:\n{f}");
            let compare = f.find(comparison).expect("a comparison");
            let pick = f.find("cmovaeq").expect("a pick of the adjustment");
            let convert = f.find(conversion).unwrap();
            assert!(compare < pick && pick < convert, "{target:?}:\n{f}");
            assert!(f[pick..convert].contains(adjustment), "{target:?}:\n{f}");
            assert!(f[convert..].contains("xorq"), "{target:?}:\n{f}");
        }
    }
}

#[test]
fn division_by_a_power_of_two_shifts() {
    let text = assembly(
        "abi lowered
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i32 4
    v3 = sdiv.i32 v0, v2
    v4 = srem.i32 v1, v2
    v5 = udiv.i32 v0, v2
    v6 = urem.i32 v1, v2
    v7 = iadd.i32 v3, v4
    v8 = iadd.i32 v5, v6
    v9 = iadd.i32 v7, v8
    return v9
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(!f.contains("div"), "{f}");
    assert!(f.contains("sarl\t$2, "), "{f}");
    assert!(f.contains("shrl\t$2, "), "{f}");
    assert!(f.contains("andl\t$3, "), "{f}");
    assert!(f.contains("andl\t$-4, "), "{f}");
}

#[test]
fn scaled_offsets_fold_into_indexed_operands() {
    let text = assembly(
        "abi lowered
function @f(ptr, i32) -> i32 external {
block0(v0: ptr, v1: i32):
    v2 = sext.i64 v1
    v3 = iconst.i64 4
    v4 = imul.i64 v2, v3
    v5 = ptr_add v0, v4
    v6 = iconst.i64 8
    v7 = ptr_add v5, v6
    v8 = load.i32 v7, align 4
    store.i32 v8, v5, align 4
    return v8
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(
        f.contains("8(%rdi,%rax,4)") || f.contains("8(%rdi,%rcx,4)"),
        "{f}"
    );
    assert!(!f.contains("shl"), "{f}");
    assert!(!f.contains("imul"), "{f}");
}

#[test]
fn indexed_symbol_bases_are_loaded_once() {
    let text = assembly(
        "abi lowered
global @table internal size 64, align 4 = zero
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1(v1, v1)
block1(v2: i32, v3: i32):
    v4 = icmp.i32 slt v2, v0
    brif v4, block2, block3
block2:
    v5 = sext.i64 v2
    v6 = iconst.i64 4
    v7 = imul.i64 v5, v6
    v8 = global_addr @table
    v9 = ptr_add v8, v7
    v10 = load.i32 v9, align 4
    v11 = iadd.i32 v3, v10
    v12 = iconst.i32 1
    v13 = iadd.i32 v2, v12
    jump block1(v13, v11)
block3:
    return v3
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert_eq!(f.matches("leaq\ttable(%rip)").count(), 1, "{f}");
    assert!(f.contains(",4), %e"), "{f}");
}

#[test]
fn small_products_and_offsets_become_lea() {
    let text = assembly(
        "abi lowered
function @f(i64, i64) -> i64 external {
block0(v0: i64, v1: i64):
    v2 = iconst.i64 3
    v3 = imul.i64 v0, v2
    v4 = iconst.i64 1
    v5 = iadd.i64 v3, v4
    v6 = iadd.i64 v1, v4
    v7 = imul.i64 v6, v1
    v8 = iadd.i64 v5, v7
    return v8
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(f.contains("leaq\t1(%rdi,%rdi,2), %"), "{f}");
    assert!(f.contains("leaq\t1(%rsi), %"), "{f}");
    assert!(!f.contains("imulq\t$3"), "{f}");
}

#[test]
fn copies_and_32_bit_additions_become_lea() {
    // `i + 1` while `i` lives on: one `lea` in place of `mov` and `add`.
    let text = assembly(
        "abi lowered
function @f(i32, ptr) -> i32 external {
block0(v0: i32, v1: ptr):
    v2 = iconst.i32 1
    v3 = iadd.i32 v0, v2
    store.i32 v3, v1, align 4
    v4 = imul.i32 v0, v3
    return v4
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(f.contains("leaq\t1(%rdi), %"), "{f}");
}

#[test]
fn compares_fuse_into_every_user_in_any_block() {
    let text = assembly(
        "abi lowered
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = icmp.i32 slt v0, v1
    v3 = iconst.i32 7
    v4 = iadd.i32 v0, v3
    jump block1
block1:
    v5 = select.i32 v2, v4, v1
    brif v2, block2, block3
block2:
    return v5
block3:
    v6 = select.i32 v2, v1, v0
    return v6
}
",
        Target::LinuxGnu,
    );
    let f = function_text(&text, "f");
    assert!(
        !f.contains("set"),
        "no compare result is materialized:\n{f}"
    );
    assert!(f.matches("cmpl\t").count() >= 2, "{f}");
}

/// A leaf function's frame of `size` bytes, one 8-byte value stored at its
/// top and read back.
fn leaf_frame(size: u32, align: u32) -> String {
    format!(
        "abi lowered
function @f(i64) -> i64 external {{
    slot0 = stack_slot {size}, align {align}
block0(v0: i64):
    v1 = stack_addr slot0
    v2 = iconst.i64 {}
    v3 = ptr_add v1, v2
    store.i64 v0, v3, align 8
    v4 = load.i64 v3, align 8
    return v4
}}
",
        size - 8
    )
}

#[test]
fn system_v_leaf_frames_live_in_the_red_zone() {
    // A 16-byte-aligned slot keeps its alignment: 8 bytes of padding put
    // it at `entry %rsp - 24`, a multiple of 16, and its top 8 bytes 16
    // bytes below the return address.
    for (size, align, top) in [(64, 8, -8), (128, 8, -8), (16, 16, -16)] {
        let text = assembly(&leaf_frame(size, align), Target::LinuxGnu);
        let f = function_text(&text, "f");
        assert!(
            !f.contains("subq") && !f.contains("addq") && !f.contains(".cfi_def_cfa_offset"),
            "the frame stays below %rsp:\n{f}"
        );
        assert!(
            f.contains(&format!("movq\t%rdi, {top}(%rsp)")),
            "the slot's top is just below the return address:\n{f}"
        );
        // Windows has no red zone.
        let text = assembly(&leaf_frame(size, align), Target::WindowsGnu);
        let f = function_text(&text, "f");
        assert!(
            f.contains("subq\t$") && f.contains(".seh_stackalloc"),
            "{f}"
        );
    }
}

#[test]
fn frames_outside_the_red_zone_move_rsp() {
    // More than 128 bytes.
    let text = assembly(&leaf_frame(136, 8), Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains("subq\t$136, %rsp\n\t.cfi_def_cfa_offset 144"),
        "{f}"
    );
    assert!(f.contains("movq\t%rdi, 128(%rsp)"), "{f}");
    // A call, whose return address would land in the frame.
    let text = assembly(
        "abi lowered
function @g(ptr) external
function @f() external {
    slot0 = stack_slot 8, align 8
block0:
    v0 = stack_addr slot0
    call @g(v0)
    return
}
",
        Target::LinuxGnu,
    );
    assert!(function_text(&text, "f").contains("subq\t$"), "{text}");
    // `stack_save` reads `%rsp`, which would then point into the frame.
    let text = assembly(
        "abi lowered
function @f(i64) -> i64 external {
    slot0 = stack_slot 8, align 8
block0(v0: i64):
    v1 = stack_addr slot0
    store.i64 v0, v1, align 8
    v2 = stack_save
    v3 = ptrtoint.i64 v2
    return v3
}
",
        Target::LinuxGnu,
    );
    assert!(function_text(&text, "f").contains("subq\t$"), "{text}");
}

#[test]
fn loop_tops_are_aligned_to_16_bytes() {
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
        let aligned: Vec<&str> = f
            .split("\t.p2align\t4\n")
            .skip(1)
            .map(|rest| rest.split_once(":\n").expect("a label follows").0)
            .collect();
        assert!(!aligned.is_empty(), "{f}");
        for label in aligned {
            let at = f.find(&format!("{label}:\n")).unwrap();
            assert!(
                f[at..].contains(&format!("\t{label}\n")),
                "{label} is the target of a back edge:\n{f}"
            );
        }
    }
    let text = assembly(ADD, Target::LinuxGnu);
    assert!(
        !function_text(&text, "add").contains(".p2align"),
        "straight-line code is not aligned:\n{text}"
    );
}

/// Every atomic operation on 1 to 8 bytes, through a register address and a
/// RIP-relative global, maps onto x86 as the C11 mapping says (see
/// `isel/atomic.rs`): `mov` loads and weaker stores, `xchg` for
/// sequentially consistent stores and exchanges, `lock xadd` and `lock
/// cmpxchg`, plain `lock` arithmetic where the old value is unused, a
/// `lock cmpxchg` loop for the rest, and `mfence` for the one
/// sequentially consistent thread fence. `assembly` also checks the
/// encoder's bytes against the assembler's.
#[test]
fn atomics_follow_the_x86_mapping() {
    let ir = "abi lowered
global @counter external size 8, align 8 = zero
function @f(ptr, i32, i8, i64, i16, f64) -> i64 external {
block0(v0: ptr, v1: i32, v2: i8, v3: i64, v4: i16, v5: f64):
    v6 = global_addr @counter
    v7 = atomic.i32 load seq_cst relaxed align 4 (v0)
    v8 = atomic.i64 load acquire relaxed align 8 (v6)
    atomic.i32 store relaxed relaxed align 4 (v0, v1)
    atomic.i32 store release relaxed align 4 (v0, v1)
    atomic.i64 store seq_cst relaxed align 8 (v6, v3)
    v9 = atomic.i8 exchange acq_rel relaxed align 1 (v0, v2)
    v10 = atomic.i64 compare_exchange seq_cst seq_cst align 8 (v0, v3, v8)
    v11 = atomic.i32 add seq_cst relaxed align 4 (v0, v1)
    v12 = atomic.i16 sub seq_cst relaxed align 2 (v0, v4)
    v13 = atomic.i64 add relaxed relaxed align 8 (v6, v3)
    v14 = atomic.i32 xor seq_cst relaxed align 4 (v0, v1)
    v15 = atomic.i64 or seq_cst relaxed align 8 (v6, v3)
    v16 = atomic.i8 nand seq_cst relaxed align 1 (v0, v2)
    v17 = atomic.i16 min seq_cst relaxed align 2 (v0, v4)
    v18 = atomic.i8 umax seq_cst relaxed align 1 (v0, v2)
    v19 = atomic.f64 fadd seq_cst relaxed align 8 (v6, v5)
    atomic.i8 thread_fence seq_cst relaxed align 1 ()
    atomic.i8 thread_fence acquire relaxed align 1 ()
    atomic.i8 thread_fence release relaxed align 1 ()
    atomic.i8 signal_fence seq_cst relaxed align 1 ()
    v20 = zext.i64 v7
    v21 = iadd.i64 v20, v10
    v22 = zext.i64 v9
    v23 = iadd.i64 v21, v22
    v24 = zext.i64 v11
    v25 = iadd.i64 v23, v24
    v26 = zext.i64 v12
    v27 = iadd.i64 v25, v26
    v28 = iadd.i64 v27, v15
    v29 = zext.i64 v16
    v30 = iadd.i64 v28, v29
    v31 = zext.i64 v17
    v32 = iadd.i64 v30, v31
    v33 = zext.i64 v18
    v34 = iadd.i64 v32, v33
    v35 = zext.i64 v14
    v36 = iadd.i64 v34, v35
    v37 = fptosi.i64 v19
    v38 = iadd.i64 v36, v37
    return v38
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let text = assembly(ir, target);
        let count = |needle: &str| text.matches(needle).count();
        assert_eq!(count("\tmfence"), 1, "{text}");
        assert_eq!(count("\txchgq\t"), 1, "{text}");
        assert_eq!(count("\txchgb\t"), 1, "{text}");
        assert_eq!(count("\tlock xaddl\t"), 1, "{text}");
        assert_eq!(count("\tlock xaddw\t"), 1, "{text}");
        assert_eq!(count("\tnegw\t"), 1, "{text}");
        assert_eq!(count("\tlock addq\t"), 1, "{text}");
        // compare_exchange, then one loop each for xor, or, nand, min,
        // umax and fadd.
        assert_eq!(count("\tlock cmpxchgq\t"), 3, "{text}");
        assert_eq!(count("\tlock cmpxchgl\t"), 1, "{text}");
        assert_eq!(count("\tlock cmpxchgb\t"), 2, "{text}");
        assert_eq!(count("\tlock cmpxchgw\t"), 1, "{text}");
        assert_eq!(count("\tlock "), 10, "{text}");
        assert!(text.contains("counter(%rip)"), "{text}");
        assert!(text.contains("\tcmovl"), "{text}");
        assert!(text.contains("\tcmova"), "{text}");
        assert!(text.contains("\taddsd\t"), "{text}");
        // No call: everything above is inline.
        assert!(!text.contains("callq"), "{text}");
    }
}

/// `i128` and byte-buffer operations call libatomic, with C's order
/// constants; the driver then links `-latomic`, also when it links the
/// object in a later step.
#[test]
fn wide_and_buffer_atomics_call_libatomic() {
    let ir = "abi lowered
function @f(ptr, ptr) external {
block0(v0: ptr, v1: ptr):
    v2 = load.i128 v1, align 16
    v3 = atomic.i128 load acquire relaxed align 16 (v0)
    atomic.i128 store seq_cst relaxed align 16 (v0, v2)
    v4 = atomic.i128 add relaxed relaxed align 16 (v0, v3)
    v5 = atomic.i128 compare_exchange acq_rel acquire align 16 (v0, v4, v2)
    v6 = iconst.i64 24
    atomic.i8 load_bytes seq_cst relaxed align 1 (v0, v1, v6)
    v7 = atomic.i8 compare_exchange_bytes release relaxed align 1 (v0, v1, v1, v6)
    store.i128 v5, v1, align 16
    store.i8 v7, v0, align 1
    return
}
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let text = assembly(ir, target);
        for routine in [
            "__atomic_load_16",
            "__atomic_store_16",
            "__atomic_fetch_add_16",
            "__atomic_compare_exchange_16",
            "__atomic_load",
            "__atomic_compare_exchange",
        ] {
            assert!(
                text.contains(&format!("callq\t{routine}")),
                "{routine}:\n{text}"
            );
        }
        assert!(!text.contains("cmpxchg16b"), "{text}");
        // Linked in one step or as an object linked later, it needs
        // libatomic.
        assert!(crate::backend::native::needs_atomic_runtime(&text));
    }
    // `__atomic_is_lock_free` is the program's to link, as in GCC and Clang.
    assert!(!crate::backend::native::needs_atomic_runtime(
        "\tcallq\t__atomic_is_lock_free\n"
    ));
}

#[test]
fn unsupported_atomics_are_refused() {
    for (operation, message) in [
        (
            "v4 = atomic.f64 fmin seq_cst relaxed align 8 (v0, v1)",
            "an atomic `fmin` of f64 values",
        ),
        (
            "v4 = atomic.i64 add seq_cst relaxed align 4 (v0, v2)",
            "an atomic access of 8 bytes aligned to only 4",
        ),
        (
            "v4 = atomic.i128 umin seq_cst relaxed align 16 (v0, v3)",
            "an atomic `umin` of i128 values",
        ),
    ] {
        let ir = format!(
            "abi lowered\nfunction @f(ptr, f64, i64, i128) external {{\nblock0(v0: ptr, v1: f64, \
             v2: i64, v3: i128):\n    {operation}\n    return\n}}\n"
        );
        let refused = refusal(&ir, Target::LinuxGnu);
        assert_eq!(
            refused,
            format!("not yet supported by the native back end: {message} (in @f)")
        );
    }
}

#[test]
fn edge_blocks_follow_the_branch_that_needs_them() {
    // The copies of `block1(v1)` get a block of their own; laid out after
    // the branch rather than at the end, a value live across the edge is
    // not live from it to the end of a long function, which made the
    // allocator quadratic in the length of `-ftrapv` code.
    let ir = "abi lowered
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    brif v0, block1(v1), block2
block2:
    v2 = iadd.i32 v1, v1
    jump block1(v2)
block1(v3: i32):
    return v3
}
";
    with_selection(ir, "f", Target::LinuxGnu, |_, func, _| {
        let Some(&MInst::Jcc { taken, .. }) = func.blocks[0].insts.last() else {
            panic!("the entry ends in a branch: {:?}", func.blocks[0].insts);
        };
        assert_eq!(taken, MBlock::new(1));
        assert!(
            matches!(func.blocks[1].insts.last(), Some(MInst::Jmp { .. })),
            "{:?}",
            func.blocks[1].insts
        );
    });
}

/// GCC's untyped calls with the registers themselves: the entry saves
/// every argument register, `%rax` and the address of the stack arguments
/// before anything else; `apply` copies the stack bytes below a moved
/// `%rsp`, reloads the registers, sets `%al` and calls, then stores both
/// x87 results and `%xmm0`/`%xmm1`; `apply_return` reloads `%rax`, `%rdx`,
/// `%xmm0` and `%xmm1`, and `%st(0)` only in a function returning `long
/// double`. Other conventions are refused.
/// GNU extension: GCC manual, "Constructing Calls".
#[test]
fn untyped_calls_save_and_reload_the_registers_themselves() {
    let ir = "abi lowered
function @callee(i64) -> i64 external
function @f(i64, f64) -> RESULT external {
block0(v0: i64, v1: f64):
    v2 = apply_args
    v3 = func_addr @callee
    v4 = iconst.i64 16
    v5 = apply v3, v2, v4
    apply_return v5
    unreachable
}
";
    let text = assembly(&ir.replace("RESULT", "i64"), Target::LinuxGnu);
    let f = function_text(&text, "f");
    // The frame is addressed from `%rbp`, since `apply` moves `%rsp`.
    assert!(f.contains("\tmovq\t%rsp, %rbp\n"), "{f}");
    let saves = f.find("\tmovq\t%rdi, ").expect(f);
    let call = f.find("\tcallq\t*").expect(f);
    assert!(saves < call, "{f}");
    for saved in [
        "\tmovq\t%rsi, ",
        "\tmovq\t%rdx, ",
        "\tmovq\t%rcx, ",
        "\tmovq\t%r8, ",
        "\tmovq\t%r9, ",
        "\tmovq\t%rax, ",
        "\tmovups\t%xmm0, ",
        "\tmovups\t%xmm7, ",
    ] {
        assert!(f[..call].contains(saved), "{saved}: {f}");
    }
    for step in ["\trep movsb\n", "\tmovl\t$8, %eax\n\tcallq\t*"] {
        assert!(f.contains(step), "{step}: {f}");
    }
    let after = &f[call..];
    assert_eq!(after.matches("\tfstpt\t").count(), 2, "{f}");
    assert_eq!(after.matches("\tfldt\t").count(), 0, "{f}");
    for reload in ["), %rax\n", "), %rdx\n", "), %xmm0\n", "), %xmm1\n"] {
        assert!(after.contains(reload), "{reload}: {f}");
    }
    let text = assembly(&ir.replace("RESULT", "f80"), Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert_eq!(f.matches("\tfldt\t").count(), 1, "{f}");
    for target in [Target::WindowsGnu, Target::WindowsMsvc] {
        let message = refusal(&ir.replace("RESULT", "i64"), target);
        assert!(message.contains("`apply_args` instruction"), "{message}");
    }
}

/// A constant offset of `i64::MIN`, as `p[-__PTRDIFF_MAX__ - 1]` writes, is
/// too far to fold into an operand's displacement: the address is computed
/// in a register instead of the selector overflowing on its magnitude.
#[test]
fn the_most_negative_offset_is_not_folded_into_an_operand() {
    let text = assembly(
        "abi lowered
function @g(ptr) -> i8 external {
block0(v0: ptr):
    v1 = iconst.i64 -9223372036854775808
    v2 = ptr_add inbounds v0, v1
    v3 = load.i8 v2, align 1
    return v3
}
",
        Target::LinuxGnu,
    );
    let g = function_text(&text, "g");
    assert!(g.contains("$-9223372036854775808"), "{g}");
}

/// An empty `byval` argument (a zero-sized GNU record with a flexible array
/// member, which Clang passes `byval` of size 0) takes one eight-byte stack
/// slot, as LLVM's `CCState::HandleByVal` gives it, so the arguments after
/// it are where Clang's code looks for them.
#[test]
fn empty_byval_arguments_take_one_stack_slot() {
    let mut assigner = crate::backend::native::conv::CallConv::SYSTEM_V.assigner();
    let empty = assigner.memory(0, 8);
    let next = assigner.memory(24, 8);
    assert_eq!((empty, next), (0, 8));
    assert_eq!(assigner.stack_bytes(), 32);
}
