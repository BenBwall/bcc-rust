//! Inline assembly: operand registers, the substituted template, saved
//! registers, flag outputs, spilled values around a statement, x87 stack
//! operands, and the refusals. Listings with inline assembly are assembled,
//! never encoded directly, so these tests read the text without the encoder
//! check.

use super::{
    function_text,
    refusal,
    spilled,
};
use crate::{
    backend::native::emit_assembly,
    ir::parse_module,
    target::Target,
    util::bump::Bump,
};

/// The listing of a textual post-ABI module for `target`.
fn listing(ir: &str, target: Target) -> String {
    let arena = Bump::new();
    let module = parse_module(&arena, ir).unwrap_or_else(|error| panic!("{error}\n{ir}"));
    let mut text = String::new();
    emit_assembly(&module, target, &mut text).unwrap_or_else(|error| panic!("{error}\n{ir}"));
    text
}

/// The text between `#APP` and `#NO_APP` of each statement, in order.
fn statements(text: &str) -> Vec<&str> {
    text.split("#APP\n")
        .skip(1)
        .map(|rest| rest.split("\n#NO_APP").next().unwrap())
        .collect()
}

/// `cpuid` with fixed registers, an output sharing its input's register,
/// and `%rbx`, which the prologue saves.
const CPUID: &str = "abi lowered
function @cpuid(i32, ptr, ptr) external {
    slot0 = stack_slot 4, align 4
    slot1 = stack_slot 4, align 4
block0(v0: i32, v1: ptr, v2: ptr):
    v3 = stack_addr slot0
    v4 = stack_addr slot1
    v5 = iconst.i32 0
    asm sideeffect \"cpuid # $0 $1 ${2:k}\" (out \"{rax}\" i32 v3, out \"{rbx}\" i32 v4, in \
                     \"{rax}\" i32 v0, in \"{rcx}\" i32 v5)
    v6 = load.i32 v3, align 4
    store.i32 v6, v1, align 4
    v7 = load.i32 v4, align 4
    store.i32 v7, v2, align 4
    return
}
";

#[test]
fn fixed_registers_are_set_around_the_statement() {
    let text = listing(CPUID, Target::LinuxGnu);
    let cpuid = function_text(&text, "cpuid");
    assert_eq!(statements(cpuid), ["\tcpuid # %eax %ebx %eax"]);
    assert!(cpuid.contains("pushq\t%rbx"), "{cpuid}");
    assert!(cpuid.contains("popq\t%rbx"), "{cpuid}");
    let before = cpuid.split("#APP").next().unwrap();
    assert!(before.contains("%rcx"), "the input is set before:\n{cpuid}");
}

/// Two inputs that are one value in one fixed register, as a global
/// register variable named twice is, hold the register together; two
/// values that need it are refused.
#[test]
fn inputs_of_one_value_share_their_fixed_register() {
    let module = |second: &str| {
        format!(
            "abi lowered
fixed registers r12

function @f(i64) -> i64 external {{
    slot0 = stack_slot 8, align 8
block0(v0: i64):
    v1 = stack_addr slot0
    v2 = intrinsic x86.read_register 12
    asm \"leaq ($1,$2), $0\" (out \"r\" i64 v1, in \"{{r12}}\" i64 v2, in \"{{r12}}\" i64 {second})
    v3 = load.i64 v1, align 8
    return v3
}}
"
        )
    };
    let text = listing(&module("v2"), Target::LinuxGnu);
    assert_eq!(statements(&text), ["\tleaq (%r12,%r12), %rax"]);
    assert!(
        refusal(&module("v0"), Target::LinuxGnu).contains("operands that need the same register")
    );
}

/// Free registers, immediates, symbols, memory, modifiers, `%=` and the
/// AT&T dialect alternative.
#[test]
fn templates_substitute_every_location() {
    let text = listing(
        "abi lowered
global @g external size 4, align 4 = zero
function @f(i64, i32, ptr) -> i64 external {
    slot0 = stack_slot 8, align 8
block0(v0: i64, v1: i32, v2: ptr):
    v3 = stack_addr slot0
    v4 = iconst.i32 7
    v5 = global_addr @g
    asm \"op $0 ${0:k} ${0:b} ${0:w} ${0:q} ${0:z} $1 ${1:c} ${1:n} $2 ${2:P} $3 ${3:H} ${:uid} \
         $(att$|intel$) $$5\" (out \"&r\" i64 v3, in \"i\" i32 v4, in \"i\" ptr v5, in \"m\" i32 \
         v2)
    v6 = load.i64 v3, align 8
    return v6
}
",
        Target::LinuxGnu,
    );
    // The early-clobber output takes the first free register, the memory
    // operand's address the next.
    assert_eq!(
        statements(&text),
        ["\top %rax %eax %al %ax %rax q $7 7 -7 $g g (%rcx) 8(%rcx) 0 att $5"]
    );
}

/// A flag output is read with `setcc` right after the statement.
#[test]
fn flag_outputs_are_set_from_the_condition() {
    let text = listing(
        "abi lowered
function @eq(i32, i32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: i32, v1: i32):
    v2 = stack_addr slot0
    asm \"cmpl $2, $1\" (out \"@ccz\" i32 v2, in \"r\" i32 v0, in \"r\" i32 v1)
    v3 = load.i32 v2, align 4
    return v3
}
",
        Target::LinuxGnu,
    );
    let after = text.split("#NO_APP\n").nth(1).unwrap();
    assert!(after.starts_with("\tsete\t"), "{text}");
}

/// Clobbered callee-saved registers are saved, `%xmm6` too on Win64.
#[test]
fn clobbered_callee_saved_registers_are_saved() {
    let ir = "abi lowered
function @f() external {
block0:
    asm sideeffect \"\" () clobber(memory, rbx, r12, xmm6)
    return
}
";
    let linux = listing(ir, Target::LinuxGnu);
    assert!(
        linux.contains("pushq\t%rbx") && linux.contains("pushq\t%r12"),
        "{linux}"
    );
    let windows = listing(ir, Target::WindowsGnu);
    assert!(windows.contains("%xmm6"), "{windows}");
}

/// With every value spilled, the moves into the statement's registers
/// read their slots directly, and the allocation checker accepts it.
#[test]
fn spilled_values_reach_the_statement() {
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let text = spilled(CPUID, target);
        assert_eq!(statements(&text).len(), 1, "{text}");
    }
}

#[test]
fn statements_the_back_end_cannot_place_are_refused() {
    let wrap = |inst: &str| {
        format!(
            "abi lowered\nfunction @f(i32) external {{\n    slot0 = stack_slot 4, align \
             4\nblock0(v0: i32):\n    v1 = stack_addr slot0\n    {inst}\n    return\n}}\n"
        )
    };
    for (inst, reason) in [
        (
            "asm \"\" () clobber(rbp)",
            "inline assembly with a clobbered %rsp or %rbp",
        ),
        (
            "asm \"$0\" (out \"@ccz\" i32 v1)",
            "inline assembly with an operand modifier the native listing does not write",
        ),
        (
            "asm \"${0:h}\" (in \"{rsi}\" i32 v0)",
            "inline assembly with an operand modifier the native listing does not write",
        ),
        (
            "asm \"\" (in \"{rax}\" i32 v0, in \"{rax}\" i32 v0)",
            "inline assembly with operands that need the same register",
        ),
        (
            "asm \"\" (in \"r\" i32 v0) clobber(rax, rcx, rdx, rbx, rsi, rdi, r8, r9, r12, r13, \
             r14, r15)",
            "inline assembly with more register operands than free registers",
        ),
        // x87 operands that break GCC's register-stack rules.
        (
            "asm \"\" (out \"f\" f64 v1)",
            "inline assembly with an x87 output in no single register (`=f`)",
        ),
        (
            "asm \"\" (out \"u\" f64 v1)",
            "inline assembly with x87 outputs that are not the top of the stack",
        ),
        (
            "asm \"\" (out \"t\" f64 v1) clobber(st0)",
            "inline assembly with x87 operands that need the same register",
        ),
        (
            "asm \"${0:k}\" (out \"t\" f64 v1)",
            "inline assembly with an operand modifier the native listing does not write",
        ),
        // Rules GCC's allocator decides, which only the back end refuses.
        (
            "v2 = fconst.f64 0x3ff0000000000000\n    v3 = fconst.f64 0x4000000000000000\n    asm \
             \"\" (in \"t\" f64 v2, in \"t\" f64 v3)",
            "inline assembly with x87 inputs of different values in one register",
        ),
        (
            "v2 = fconst.f64 0x3ff0000000000000\n    asm \"\" (out \"t\" f64 v1, in \"f\" f64 v2)",
            "inline assembly with an `f` input with no x87 register apart from the outputs'",
        ),
        // Outputs that may be missing after a jump to a goto label.
        (
            "v2 = fconst.f64 0x3ff0000000000000\n    asm goto \"\" (out \"&t\" f64 v1, in \"f\" \
             f64 v2)",
            "inline assembly with x87 outputs beside x87 inputs in a statement with goto labels",
        ),
        (
            "asm goto \"\" (out \"t\" f64 v1, out \"@ccz\" i32 v1)",
            "inline assembly with x87 outputs beside flag outputs in a statement with goto labels",
        ),
        (
            "asm goto \"\" (out \"t\" f64 v1, out \"u\" f64 v1)",
            "inline assembly with more than one x87 output in a statement with goto labels",
        ),
        (
            "v2 = load.ptr v1, align 4\n    asm goto \"\" (out \"t\" f64 v2)",
            "inline assembly with an x87 output outside the frame in a statement with goto labels",
        ),
    ] {
        let message = refusal(&wrap(inst), Target::LinuxGnu);
        assert!(
            message.ends_with(&format!("{reason} (in @f)")),
            "{inst}: {message}"
        );
    }
}

/// A frame object is addressed directly, so a memory output (as an
/// `asm goto` selector) still has a location when the statement clobbers
/// every general register.
#[test]
fn frame_memory_needs_no_register() {
    let text = listing(
        "abi lowered
function @f() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    asm sideeffect \"movl $$1, $0\" (out \"m\" i32 v0) clobber(rax, rcx, rdx, rbx, rsi, rdi, r8, \
         r9, r10, r11, r12, r13, r14, r15)
    v1 = load.i32 v0, align 4
    return v1
}
",
        Target::LinuxGnu,
    );
    let [statement] = statements(&text)[..] else {
        panic!("{text}");
    };
    assert!(
        statement.starts_with("\tmovl $1, ") && statement.ends_with("(%rsp)"),
        "{statement}"
    );
}

/// A `+m` operand's output and read share one address register.
#[test]
fn update_memory_operands_share_their_address() {
    let text = listing(
        "abi lowered
function @f(ptr) external {
block0(v0: ptr):
    asm \"addl $$1, $0 # $1\" (out \"m\" i32 v0, in \"m\" i32 v0)
    return
}
",
        Target::LinuxGnu,
    );
    let [statement] = statements(&text)[..] else {
        panic!("{text}");
    };
    let (first, second) = statement
        .strip_prefix("\taddl $1, ")
        .and_then(|rest| rest.split_once(" # "))
        .unwrap_or_else(|| panic!("{statement}"));
    assert_eq!(first, second, "{statement}");
    let before = text.split("#APP").next().unwrap();
    assert_eq!(before.matches("movq").count(), 1, "{text}");
}

/// `%V` is the naked 64-bit register, whatever the operand's width, as GCC
/// prints it: an `int` in `%eax` is `rax`, so `movq %%%V0` is `movq %rax`.
/// GNU extension: GCC manual, "x86 Operand Modifiers".
#[test]
fn naked_registers_are_64_bits_wide() {
    let text = listing(
        "abi lowered
function @f(i32, i8) external {
block0(v0: i32, v1: i8):
    asm sideeffect \"movq %${0:V}, %r11 # ${1:V} $0 $1\" (in \"{rax}\" i32 v0, in \"{rbx}\" i8 v1) \
         clobber(r11)
    return
}
",
        Target::LinuxGnu,
    );
    assert_eq!(statements(&text), ["\tmovq %rax, %r11 # rbx %eax %bl"]);
}

/// The most constrained operand chooses first: with `%rcx`-`%rbx`
/// clobbered, the `Q` input takes `%rax` and the unrestricted early-clobber
/// output another register, as GCC assigns
/// `asm ("movl %1,%0" : "=&r"(out) : "Q"(x) : "rcx", "rdx", "rbx")`.
#[test]
fn constrained_operands_choose_registers_first() {
    let text = listing(
        "abi lowered
function @f(i32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: i32):
    v1 = stack_addr slot0
    asm \"movl $1, $0\" (out \"&r\" i32 v1, in \"{rax,rcx,rdx,rbx}\" i32 v0) clobber(rcx, rdx, rbx)
    v2 = load.i32 v1, align 4
    return v2
}
",
        Target::LinuxGnu,
    );
    let [statement] = statements(&text)[..] else {
        panic!("{text}");
    };
    let (input, output) = statement
        .strip_prefix("\tmovl %")
        .and_then(|rest| rest.split_once(", %"))
        .unwrap_or_else(|| panic!("{statement}"));
    assert_eq!(input, "eax", "{statement}");
    assert!(
        !["eax", "ecx", "edx", "ebx"].contains(&output),
        "{statement}"
    );
}

/// The x87 mnemonics of `function` before `#APP` and after `#NO_APP`: the
/// pushes and pops selection puts around the statement.
fn x87_around(function: &str) -> (Vec<&str>, Vec<&str>) {
    let (before, rest) = function.split_once("#APP\n").unwrap();
    let after = rest.split_once("#NO_APP\n").unwrap().1;
    (x87_mnemonics(before), x87_mnemonics(after))
}

/// The mnemonics in `part` that start with `f`, which only x87
/// instructions do.
fn x87_mnemonics(part: &str) -> Vec<&str> {
    part.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|mnemonic| mnemonic.starts_with('f'))
        .collect()
}

/// glibc's `fpatan` shape: the tied input and the clobbered `%st(1)` are
/// popped by the template, so only the output is popped afterwards.
/// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
const X87_ATAN2: &str = "abi lowered
function @atan2(ptr, ptr, ptr) external {
block0(v0: ptr, v1: ptr, v2: ptr):
    v3 = load.f80 v0, align 16
    v4 = load.f80 v1, align 16
    asm sideeffect \"fpatan # $0 $1 $2\" (out \"t\" f80 v2, in \"0\" f80 v3, in \"u\" f80 v4) \
                         clobber(st1)
    return
}
";

/// `fucomip` pops `%st`, as its clobber says; the compiler pops `%st(1)`.
/// The operands are a `double` and a `float`, and a flag is read.
const X87_COMPARE: &str = "abi lowered
function @above(f64, f32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: f64, v1: f32):
    v2 = stack_addr slot0
    asm \"fucomip $2, $1\" (out \"@cca\" i32 v2, in \"t\" f64 v0, in \"u\" f32 v1) clobber(st0)
    v3 = load.i32 v2, align 4
    return v3
}
";

/// Two outputs, `%st` and `%st(1)`, of different types, and `f` inputs
/// below the tied one; `&` keeps the `f` inputs out of the second output's
/// register.
const X87_OUTPUTS: &str = "abi lowered
function @split(f64, f64, f32, ptr, ptr) external {
block0(v0: f64, v1: f64, v2: f32, v3: ptr, v4: ptr):
    asm \"op $0 $1 $2 $3 $4\" (out \"t\" f64 v3, out \"&u\" f32 v4, in \"0\" f64 v0, in \"f\" f64 \
                           v1, in \"f\" f32 v2)
    return
}
";

/// `asm goto` whose template jumps to its label before `fld1` pushes the
/// output: the labels are stubs inside the template, so every path reaches
/// the code after it.
const X87_GOTO_OUTPUT: &str = "abi lowered
function @one(i32) -> f64 external {
    slot0 = stack_slot 8, align 8
    slot1 = stack_slot 4, align 4
block0(v0: i32):
    v1 = stack_addr slot0
    v2 = stack_addr slot1
    asm sideeffect goto \"jmp 1f; fld1; 1: # $0 $1\" (out \"t\" f64 v1, out \"m\" i32 v2)
    v3 = load.f64 v1, align 8
    return v3
}
";

/// A tied output of a goto statement replaces its input on every path,
/// and inputs are popped on every path, as GCC assumes.
const X87_GOTO_TIED: &str = "abi lowered
function @root(f64, f64) -> f64 external {
    slot0 = stack_slot 8, align 8
block0(v0: f64, v1: f64):
    v2 = stack_addr slot0
    asm sideeffect goto \"fsqrt\" (out \"t\" f64 v2, in \"0\" f64 v0, in \"u\" f64 v1)
    v3 = load.f64 v2, align 8
    return v3
}
";

/// One value in `%st` twice, as GCC gives equal inputs one register.
const X87_SHARED: &str = "abi lowered
function @twice(f64, f64) external {
block0(v0: f64, v1: f64):
    asm sideeffect \"op $0 $1 $2\" (in \"t\" f64 v0, in \"u\" f64 v1, in \"t\" f64 v0) clobber(st0)
    return
}
";

/// The output a goto statement pushes without an input may be missing
/// after a jump, so it is popped only when `%st` holds a value; no pop
/// follows the statement. Tied outputs and inputs are on the stack on
/// every path.
/// GNU extension: GCC manual, "Goto Labels".
#[test]
fn goto_statements_pop_the_x87_outputs_they_find() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        let text = listing(X87_GOTO_OUTPUT, target);
        let function = function_text(&text, "one");
        let lines: Vec<_> = statements(function)[0].lines().collect();
        let [template, fxam, status, and, cmp, je, pop, label] = lines.as_slice() else {
            panic!("{target:?}\n{function}");
        };
        assert!(template.starts_with("\tjmp 1f; fld1; 1: # %st "));
        assert_eq!(*fxam, "\tfxam");
        // The status word is stored in the output's object.
        let object = status.strip_prefix("\tfnstsw ").unwrap();
        assert_eq!(*and, format!("\tandw $0x4500, {object}"));
        assert_eq!(*cmp, format!("\tcmpw $0x4100, {object}"));
        let empty = je.strip_prefix("\tje ").unwrap();
        assert!(empty.starts_with(".Lbcc_x87_empty"), "{function}");
        assert_eq!(*pop, format!("\tfstpl {object}"));
        assert_eq!(*label, format!("{empty}:"));
        assert_eq!(
            x87_around(function),
            (vec![], vec![]),
            "{target:?}\n{function}"
        );

        let text = listing(X87_GOTO_TIED, target);
        let function = function_text(&text, "root");
        assert_eq!(statements(function), ["\tfsqrt"]);
        assert_eq!(
            x87_around(function),
            (vec!["fldl", "fldl"], vec!["fstpl", "fstp"]),
            "{target:?}\n{function}"
        );
    }
}

/// `"t" (a), "u" (b), "t" (a)`: the repeated value is pushed once and
/// both operands name `%st`.
#[test]
fn equal_x87_inputs_are_pushed_once() {
    let text = listing(X87_SHARED, Target::LinuxGnu);
    let function = function_text(&text, "twice");
    assert_eq!(statements(function), ["\top %st %st(1) %st"]);
    assert_eq!(
        x87_around(function),
        (vec!["fldl", "fldl"], vec!["fstp"]),
        "{function}"
    );
}

#[test]
fn x87_operands_are_pushed_named_and_popped() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        let text = listing(X87_ATAN2, target);
        let function = function_text(&text, "atan2");
        assert_eq!(statements(function), ["\tfpatan # %st %st %st(1)"]);
        assert_eq!(
            x87_around(function),
            (vec!["fldt", "fldt"], vec!["fstpt"]),
            "{target:?}\n{function}"
        );

        let text = listing(X87_COMPARE, target);
        let function = function_text(&text, "above");
        assert_eq!(statements(function), ["\tfucomip %st(1), %st"]);
        // `%st(1)` is pushed first; the flag is read before the stack is
        // emptied.
        assert_eq!(
            x87_around(function),
            (vec!["flds", "fldl"], vec!["fstp"]),
            "{target:?}\n{function}"
        );
        let after = function.split("#NO_APP\n").nth(1).unwrap();
        assert!(after.starts_with("\tseta\t"), "{function}");
        assert!(after.contains("\tfstp\t%st(0)\n"), "{function}");

        let text = listing(X87_OUTPUTS, target);
        let function = function_text(&text, "split");
        // The tied input is the top; the later `f` input lies above the
        // earlier one. The outputs are named by their places on exit.
        assert_eq!(statements(function), ["\top %st %st(1) %st %st(2) %st(1)"]);
        assert_eq!(
            x87_around(function),
            (
                vec!["fldl", "flds", "fldl"],
                vec!["fstpl", "fstps", "fstp", "fstp"]
            ),
            "{target:?}\n{function}"
        );
    }
}

/// With every value spilled the pushes read the spill slots, and the
/// allocation checker accepts the statements.
#[test]
fn spilled_x87_operands_reach_the_statement() {
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        for ir in [X87_ATAN2, X87_COMPARE, X87_OUTPUTS] {
            let text = spilled(ir, target);
            assert_eq!(statements(&text).len(), 1, "{text}");
        }
    }
}

/// musl's system call of four arguments (`arch/x86_64/syscall_arch.h`): the
/// fourth goes in `%r10` through a local register variable, and `syscall`
/// clobbers `%rcx` and `%r11`. Storing the sum after the statement through
/// a pointer makes spill code need both scratch registers.
const SYSCALL4: &str = "abi lowered
function @syscall4(i64, i64, i64, i64, i64, ptr) -> i64 external {
    slot0 = stack_slot 8, align 8
block0(v0: i64, v1: i64, v2: i64, v3: i64, v4: i64, v8: ptr):
    v5 = stack_addr slot0
    asm sideeffect \"syscall # $5\" (out \"{rax}\" i64 v5, in \"{rax}\" i64 v0, in \"{rdi}\" i64 \
                        v1, in \"{rsi}\" i64 v2, in \"{rdx}\" i64 v3, in \"{r10}\" i64 v4) \
                        clobber(rcx, r11)
    v6 = load.i64 v5, align 8
    v7 = iadd.i64 v6, v4
    store.i64 v7, v8, align 8
    return v7
}
";

/// An operand fixed in `%r10` or `%r11` moves the function's spill scratch
/// registers to `%r15` and `%r14`, which the prologue then saves, in both
/// conventions; the allocation checker proves the spilled function.
/// GNU extension: GCC manual, "Specifying Registers for Local Variables".
#[test]
fn operands_fixed_in_r10_move_the_spill_scratch_registers() {
    for target in [Target::LinuxGnu, Target::WindowsMsvc] {
        let text = listing(SYSCALL4, target);
        assert_eq!(statements(&text), ["\tsyscall # %r10"], "{target:?}");
        assert!(
            !text.contains("%r15") && !text.contains("%r14"),
            "{target:?}:\n{text}"
        );
        let text = spilled(SYSCALL4, target);
        assert_eq!(statements(&text), ["\tsyscall # %r10"], "{target:?}");
        let after = text.split("#NO_APP").nth(1).unwrap();
        assert!(
            after.contains("%r15") && after.contains("%r14"),
            "{target:?}:\n{text}"
        );
        assert!(
            !after.contains("%r11") && !after.contains("%r10"),
            "{target:?}:\n{text}"
        );
        assert!(
            text.contains("pushq\t%r15") && text.contains("pushq\t%r14"),
            "{target:?}:\n{text}"
        );
    }
    // Clobbering `%r11` alone keeps the usual pair.
    let clobber_only = SYSCALL4
        .replace(", in \"{r10}\" i64 v4", "")
        .replace(" # $5", "");
    let text = spilled(&clobber_only, Target::LinuxGnu);
    assert!(text.contains("%r11") && !text.contains("%r15"), "{text}");
}

/// Fixed operands take the next free candidates, global register variables
/// are passed over, and a function that leaves fewer than two is refused.
#[test]
fn spill_scratch_registers_avoid_fixed_operands() {
    let module = |fixed: &str, operands: &str| {
        format!(
            "abi lowered\n{fixed}\nfunction @f(i64, i64) -> i64 external {{\nblock0(v0: i64, v1: \
             i64):\n    asm sideeffect \"\" ({operands})\n    v2 = iadd.i64 v0, v1\n    return \
             v2\n}}\n"
        )
    };
    // The sum after the statement reloads one spilled value, into the
    // first scratch register.
    let text = spilled(
        &module("", "in \"{r11}\" i64 v0, in \"{r15}\" i64 v1"),
        Target::LinuxGnu,
    );
    let after = text.split("#NO_APP").nth(1).unwrap();
    assert!(after.contains("%r14") && !after.contains("%r11"), "{text}");
    let text = spilled(
        &module("fixed registers r14", "in \"{r10}\" i64 v0"),
        Target::LinuxGnu,
    );
    let after = text.split("#NO_APP").nth(1).unwrap();
    assert!(after.contains("%r15") && !after.contains("%r14"), "{text}");
    assert!(!text.contains("pushq\t%r14"), "{text}");
    let message = refusal(
        &module(
            "",
            "in \"{r10}\" i64 v0, in \"{r15}\" i64 v1, in \"{r14}\" i64 v1, in \"{r13}\" i64 v1, \
             in \"{r12}\" i64 v1",
        ),
        Target::LinuxGnu,
    );
    assert!(
        message.ends_with(
            "inline assembly with operands fixed in %r10 or %r11 and fewer than two of %rbx and \
             %r12-%r15 free for spill code (in @f)"
        ),
        "{message}"
    );
}

/// With the spill scratch registers moved, `%r11` and `%r10` are free for
/// operands, and an output that is not early-clobber may share a fixed
/// input's register: a statement that fixes an input in `%r10` and
/// clobbers every other register but the scratch registers still has a
/// register for its output, as in GCC, Clang and bcc's LLVM back end.
#[test]
fn operands_take_the_registers_the_scratch_registers_left() {
    let ir = |clobbers: &str| {
        format!(
            "abi lowered\nfunction @f(i64) -> i64 external {{\n    slot0 = stack_slot 8, align \
             8\nblock0(v0: i64):\n    v1 = stack_addr slot0\n    asm sideeffect \"movq $1, $0\" \
             (out \"r\" i64 v1, in \"{{r10}}\" i64 v0) clobber({clobbers})\n    v2 = load.i64 v1, \
             align 8\n    return v2\n}}\n"
        )
    };
    let text = listing(
        &ir("rax, rcx, rdx, rsi, rdi, r8, r9, rbx, r12, r13"),
        Target::LinuxGnu,
    );
    assert_eq!(statements(&text), ["\tmovq %r10, %r11"], "{text}");
    // `%r11` clobbered too: the output shares the input's register.
    let text = listing(
        &ir("rax, rcx, rdx, rsi, rdi, r8, r9, rbx, r11, r12, r13"),
        Target::LinuxGnu,
    );
    assert_eq!(statements(&text), ["\tmovq %r10, %r10"], "{text}");
    // An early-clobber output may not share it.
    let early =
        ir("rax, rcx, rdx, rsi, rdi, r8, r9, rbx, r11, r12, r13").replace("\"r\"", "\"&r\"");
    assert!(
        refusal(&early, Target::LinuxGnu).contains("more register operands than free registers")
    );
}

/// The spill scratch registers are none that an asm statement of the
/// function clobbers or fixes an operand in.
#[test]
fn spill_scratch_registers_avoid_clobbered_registers() {
    let text = spilled(
        "abi lowered\nfunction @f(i64, i64) -> i64 external {\nblock0(v0: i64, v1: i64):\n    asm \
         sideeffect \"\" (in \"{r10}\" i64 v0) clobber(r15)\n    v2 = iadd.i64 v0, v1\n    return \
         v2\n}\n",
        Target::LinuxGnu,
    );
    let after = text.split("#NO_APP").nth(1).unwrap();
    assert!(after.contains("%r14"), "{text}");
    // `%r15` is saved, as the statement clobbers it, and holds nothing.
    assert!(
        after
            .lines()
            .filter(|line| line.contains("%r15"))
            .all(|line| line.starts_with("\tpopq") || line.contains(".cfi")),
        "{text}"
    );
}
