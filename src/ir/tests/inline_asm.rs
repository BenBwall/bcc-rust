//! Inline assembly: the textual form round-trips every operand kind and
//! clobber, the builder adds descriptors to the module, and the verifier
//! keeps the descriptor's operand rules.

use super::*;

/// Register, memory, immediate, tied and flag operands, an aggregate memory
/// operand and every clobber kind.
const ASM: &str = "\
function @f(i32, ptr, ptr) -> i32 external {
    slot0 = stack_slot 4, align 4
    slot1 = stack_slot 4, align 4
block0(v0: i32, v1: ptr, v2: ptr):
    v3 = stack_addr slot0
    v4 = stack_addr slot1
    v5 = iconst.i32 5
    v6 = func_addr @f
    asm sideeffect \"op $0 ${1:k} $$5 ${:uid} $(a$|b$) \\u{22}\" (out \"&r\" i32 v3, out \"m\" i32 \
                   v1, out \"@ccz\" i32 v4, in \"{rax,rbx}\" i32 v0, in \"i\" i32 v5, in \"i\" \
                   ptr v6, in \"m\" i8 bytes 16 v2, in \"0\" i32 v0) clobber(memory, flags, rcx, \
                   r12, xmm3, st0, st2, mm1, k2)
    asm \"\" ()
    asm sideeffect goto \"jmp 1f; 1:\" ()
    asm goto \"\" ()
    v7 = load.i32 v3, align 4
    return v7
}
";

/// x87 stack operands: `t` written and read through a tie, `u`, which the
/// `st1` clobber says the assembly pops, and `f`, with `long double` and
/// `double`.
/// GNU extension: GCC manual, "Machine Constraints", x86 family.
const X87: &str = "\
function @g(f80, f80, ptr, f64) -> f80 external {
block0(v0: f80, v1: f80, v2: ptr, v3: f64):
    asm \"fprem\" (out \"t\" f80 v2, in \"u\" f80 v1, in \"0\" f80 v0, in \"f\" f64 v3) \
                   clobber(st1)
    v4 = load.f80 v2, align 16
    return v4
}
";

/// 32- and 64-byte vectors in `%ymm` and `%zmm` registers: each operand is
/// the address of its object, an output and its tied input included.
/// GNU extension: GCC manual, "Machine Constraints", x86 family.
const VECTORS: &str = "\
function @h(ptr, ptr, ptr) external {
block0(v0: ptr, v1: ptr, v2: ptr):
    asm \"vpaddq $2, $1, $0\" (out \"x32\" ptr bytes 32 v2, in \"x32\" ptr bytes 32 v0, in \"v32\" \
                       ptr bytes 32 v1) clobber(xmm1)
    asm \"vpaddq ${0:t}, ${0:g}, ${0:x}\" (out \"v64\" ptr bytes 64 v2, in \"0\" ptr bytes 64 v2) \
                       clobber(xmm16, k1)
    asm \"\" (out \"{ymm3}\" ptr bytes 32 v2, in \"{zmm19}\" ptr bytes 64 v0)
    return
}
";

/// Operands a local register variable places in its SSE register.
/// GNU extension: GCC manual, "Local Register Variables".
const SSE_REGISTERS: &str = "\
function @k(f64, i128) external {
block0(v0: f64, v1: i128):
    asm \"\" (in \"{xmm3}\" f64 v0, in \"{xmm15}\" i128 v1)
    return
}
";

#[test]
fn inline_asm_round_trips_and_verifies() {
    assert_round_trip(ASM);
    assert!(verify_text(ASM).is_empty(), "{:?}", verify_text(ASM));
    assert_round_trip(X87);
    assert!(verify_text(X87).is_empty(), "{:?}", verify_text(X87));
    assert_round_trip(VECTORS);
    assert!(
        verify_text(VECTORS).is_empty(),
        "{:?}",
        verify_text(VECTORS)
    );
    assert_round_trip(SSE_REGISTERS);
    assert!(
        verify_text(SSE_REGISTERS).is_empty(),
        "{:?}",
        verify_text(SSE_REGISTERS)
    );
}

#[test]
fn builder_adds_the_descriptor_to_the_module() {
    let arena = Bump::new();
    let mut module = Module::new(&arena);
    let signature = module.intern_signature(&[], None, false);
    let func = module.declare_function("g", signature, Linkage::External);
    let mut builder = FunctionBuilder::new(&mut module, func);
    let entry = builder.create_entry_block();
    builder.switch_to_block(entry);
    let operands = [AsmOperand {
        output:        false,
        early_clobber: false,
        constraint:    AsmConstraint::Sse,
        ty:            Type::F64,
        bytes:         8,
    }];
    let value = builder.fconst(Type::F64, 0);
    _ = builder.inline_asm(
        &InlineAsm {
            template:     "nop # $0",
            operands:     &operands,
            clobbers:     AsmClobbers::default(),
            side_effects: true,
            jumps:        false,
        },
        &[value],
    );
    builder.ret(None);
    builder.finish();
    let text = module.to_string();
    assert!(
        text.contains("asm sideeffect \"nop # $0\" (in \"x\" f64 v0)"),
        "{text}"
    );
    assert_eq!(verify(&module, Profile::PreAbi), Vec::<String>::new());
}

#[test]
fn verifier_keeps_the_operand_rules() {
    let cases = [
        ("asm \"\" (in \"r\" i32 v0, in \"r\" i32 v0)", ""),
        (
            "asm \"\" (in \"r\" i64 v0)",
            "operand 0 is i32, expected i64",
        ),
        (
            "asm \"\" (out \"r\" i32 v0)",
            "operand 0 is i32, expected ptr",
        ),
        (
            "asm \"\" (in \"r\" i32 v0, out \"r\" i32 v1)",
            "an output follows an input",
        ),
        (
            "asm \"\" (in \"x\" i32 v0)",
            "an SSE register holds a f32, f64, f128 or i128",
        ),
        (
            "asm \"\" (in \"x32\" i32 v0)",
            "a vector register holds the 32 or 64 bytes at a ptr",
        ),
        (
            "asm \"\" (in \"v64\" ptr bytes 32 v1)",
            "a vector register holds the 32 or 64 bytes at a ptr",
        ),
        (
            "asm \"\" (in \"{xmm3}\" i32 v0)",
            "an SSE register holds a f32, f64, f128 or i128",
        ),
        (
            "asm \"\" (in \"{ymm3}\" ptr bytes 64 v1)",
            "a vector register holds the 32 or 64 bytes at a ptr",
        ),
        (
            "asm \"\" (in \"t\" i32 v0)",
            "an x87 register holds a f32, f64 or f80",
        ),
        (
            "asm \"\" (in \"i\" i32 v0)",
            "an immediate is not an iconst, global_addr or func_addr",
        ),
        (
            "asm \"\" (in \"0\" i32 v0)",
            "a tied input names no register output of its type",
        ),
        (
            "asm \"\" (out \"r\" i64 v1, in \"0\" i32 v0)",
            "a tied input names no register output of its type",
        ),
        (
            "asm \"\" (in \"@ccz\" i32 v0)",
            "a flag operand is not an integer output",
        ),
        (
            "asm \"\" (out \"@ccz\" i128 v1)",
            "a flag operand is not an integer output of at most 64 bits",
        ),
        ("asm \"\" (in \"&r\" i32 v0)", "an input is early-clobber"),
        (
            "asm \"$1\" (in \"r\" i32 v0)",
            "the template names a missing operand",
        ),
        (
            "asm \"$x\" (in \"r\" i32 v0)",
            "the template has a malformed `$` escape",
        ),
        (
            "asm \"${0\" (in \"r\" i32 v0)",
            "the template has a malformed `$` escape",
        ),
    ];
    for (inst, expected) in cases {
        let text = format!(
            "function @f(i32, ptr) external {{\nblock0(v0: i32, v1: ptr):\n    {inst}\n    \
             return\n}}\n"
        );
        let errors = verify_text(&text);
        if expected.is_empty() {
            assert!(errors.is_empty(), "{inst}: {errors:?}");
        } else {
            assert!(
                errors.iter().any(|error| error.contains(expected)),
                "{inst}: expected {expected}, got {errors:?}"
            );
        }
    }
}

#[test]
fn malformed_operands_do_not_parse() {
    for inst in [
        "asm \"\" (both \"r\" i32 v0)",
        "asm \"\" (in \"q\" i32 v0)",
        "asm \"\" (in \"{rsx}\" i32 v0)",
        "asm \"\" (in \"r\" i32 v0) clobber(rfoo)",
    ] {
        let text =
            format!("function @f(i32) external {{\nblock0(v0: i32):\n    {inst}\n    return\n}}\n");
        let arena = Bump::new();
        assert!(parse_module(&arena, &text).is_err(), "{inst}");
    }
}

#[test]
fn template_pieces_follow_llvm_syntax() {
    use super::super::inline_asm::{
        TemplatePiece,
        template_pieces,
    };
    let pieces: Vec<_> = template_pieces("a$0 ${12:k}$$ ${:uid}$(x$|y$)")
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        pieces,
        [
            TemplatePiece::Text("a"),
            TemplatePiece::Operand {
                operand:  0,
                modifier: None,
            },
            TemplatePiece::Text(" "),
            TemplatePiece::Operand {
                operand:  12,
                modifier: Some(b'k'),
            },
            TemplatePiece::Text("$"),
            TemplatePiece::Text(" "),
            TemplatePiece::UniqueId,
            TemplatePiece::DialectOpen,
            TemplatePiece::Text("x"),
            TemplatePiece::DialectNext,
            TemplatePiece::Text("y"),
            TemplatePiece::DialectClose,
        ]
    );
}

/// An x87 output of the statement in `%st(register)`.
fn written(operand: u32, register: u8) -> X87Use {
    X87Use {
        operand,
        output: true,
        early_clobber: false,
        place: X87Place::Fixed(register),
    }
}

/// An x87 input of the statement.
fn read(operand: u32, place: X87Place) -> X87Use {
    X87Use {
        operand,
        output: false,
        early_clobber: false,
        place,
    }
}

const TOP: X87Place = X87Place::Fixed(0);
const SECOND: X87Place = X87Place::Fixed(1);

/// The entry stack, the exit stack and the inputs left for the compiler to
/// pop, for the statements GCC 13.3 accepts.
/// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
#[test]
fn x87_plans_follow_gccs_stack_rules() {
    let plan = |uses: &[X87Use], clobbers: u8| {
        let plan = X87Plan::new(uses.iter().copied(), clobbers)
            .unwrap_or_else(|fault| panic!("{uses:?}: {fault:?}"));
        (
            plan.entry().to_vec(),
            plan.exit().to_vec(),
            plan.remaining(),
        )
    };
    // `"fsqrt" : "=t" (r) : "0" (x)`.
    assert_eq!(
        plan(&[written(0, 0), read(1, X87Place::Tied(0))], 0),
        (vec![1], vec![0], 0)
    );
    // `"fpatan" : "=t" (r) : "0" (x), "u" (y) : "st(1)"`: both popped.
    assert_eq!(
        plan(
            &[written(0, 0), read(1, X87Place::Tied(0)), read(2, SECOND)],
            0b10
        ),
        (vec![1, 2], vec![0], 0)
    );
    // `"fscale" : "=t" (r) : "0" (x), "u" (n)`: `n` is left.
    assert_eq!(
        plan(
            &[written(0, 0), read(1, X87Place::Tied(0)), read(2, SECOND)],
            0
        ),
        (vec![1, 2], vec![0], 1)
    );
    // `"fucomip" : : "t" (a), "u" (b) : "st"` pops `a`; without the clobber
    // neither is popped; `"u" (b), "t" (a)` is the same stack.
    assert_eq!(
        plan(&[read(0, TOP), read(1, SECOND)], 1),
        (vec![0, 1], vec![], 1)
    );
    assert_eq!(
        plan(&[read(0, SECOND), read(1, TOP)], 0),
        (vec![1, 0], vec![], 2)
    );
    // Outputs alone are pushed: `"fld1; fldz" : "=t" (a), "=u" (b)`.
    assert_eq!(
        plan(&[written(0, 0), written(1, 1)], 0),
        (vec![], vec![0, 1], 0)
    );
    // `"fxch" : "=t" (a), "=u" (b) : "0" (x), "1" (y)`.
    assert_eq!(
        plan(
            &[
                written(0, 0),
                written(1, 1),
                read(2, X87Place::Tied(0)),
                read(3, X87Place::Tied(1))
            ],
            0
        ),
        (vec![2, 3], vec![0, 1], 0)
    );
    // `f` inputs lie below `t` and `u`, a later one above an earlier one,
    // and are never popped: a clobber is scratch space to them.
    assert_eq!(
        plan(
            &[
                read(0, X87Place::Any),
                read(1, SECOND),
                read(2, X87Place::Any),
                read(3, TOP)
            ],
            0
        ),
        (vec![3, 1, 2, 0], vec![], 4)
    );
    assert_eq!(plan(&[read(0, X87Place::Any)], 1), (vec![0], vec![], 1));
    // `"fld %1" : "=&t" (r) : "f" (x)`: the output is pushed above `x`.
    let early = X87Use {
        early_clobber: true,
        ..written(0, 0)
    };
    assert_eq!(
        plan(&[early, read(1, X87Place::Any)], 0),
        (vec![1], vec![0], 1)
    );
    // Clobbers below the operands are scratch registers.
    assert_eq!(
        plan(&[written(0, 0), read(1, X87Place::Tied(0))], 0b1100_0000),
        (vec![1], vec![0], 0)
    );
    assert_eq!(plan(&[read(0, TOP)], 0b10), (vec![0], vec![], 1));
}

/// A template names an output by its exit position and an input by its
/// entry position.
#[test]
fn x87_positions_name_outputs_on_exit_and_inputs_on_entry() {
    let uses = [
        written(0, 0),
        written(1, 1),
        read(2, X87Place::Tied(1)),
        read(3, X87Place::Tied(0)),
        read(4, X87Place::Any),
    ];
    let plan = X87Plan::new(uses.iter().copied(), 0).unwrap();
    let positions: Vec<_> = (0..6).map(|operand| plan.position(operand)).collect();
    assert_eq!(
        positions,
        [Some(0), Some(1), Some(1), Some(0), Some(2), None]
    );
}

/// The statements GCC 13.3 rejects, each with the rule it names.
/// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
#[test]
fn x87_plans_report_the_rule_gcc_names() {
    let early = X87Use {
        early_clobber: true,
        ..written(0, 0)
    };
    let any_output = X87Use {
        place: X87Place::Any,
        ..written(0, 0)
    };
    let cases: &[(&[X87Use], u8, X87Fault)] = &[
        // `"=f" (r)`.
        (&[any_output], 0, X87Fault::OutputClass(0)),
        // `"=t" (r) : "0" (x) : "st"`.
        (
            &[written(0, 0), read(1, X87Place::Tied(0))],
            1,
            X87Fault::Impossible(0),
        ),
        // `"=u" (r)`, with and without a `"st"` clobber.
        (&[written(0, 1)], 0, X87Fault::OutputsNotAtTop),
        (&[written(0, 1)], 1, X87Fault::OutputsNotAtTop),
        // `"t" (a), "u" (b) : "st(1)"`.
        (
            &[read(0, TOP), read(1, SECOND)],
            0b10,
            X87Fault::PoppedNotAtTop,
        ),
        // `"=t" (r), "=u" (s) : "1" (a)`.
        (
            &[written(0, 0), written(1, 1), read(2, X87Place::Tied(1))],
            0,
            X87Fault::PoppedNotAtTop,
        ),
        // `"u" (b)`.
        (&[read(0, SECOND)], 0, X87Fault::UsedNotAtTop),
        // `"=t" (r) : "t" (a)`.
        (&[written(0, 0), read(1, TOP)], 0, X87Fault::EarlyClobber(0)),
        // `"=t" (r), "=u" (s) : "0" (a), "u" (b)`.
        (
            &[
                written(0, 0),
                written(1, 1),
                read(2, X87Place::Tied(0)),
                read(3, SECOND),
            ],
            0,
            X87Fault::EarlyClobber(1),
        ),
        // `"=&t" (r) : "t" (a)`, `"=t" (r), "=t" (s)` and `"=t" (r) : "0" (a),
        // "0" (b)`.
        (&[early, read(1, TOP)], 0, X87Fault::Impossible(1)),
        (&[written(0, 0), written(1, 0)], 0, X87Fault::Impossible(1)),
        (
            &[
                written(0, 0),
                read(1, X87Place::Tied(0)),
                read(2, X87Place::Tied(0)),
            ],
            0,
            X87Fault::Impossible(2),
        ),
    ];
    for &(uses, clobbers, fault) in cases {
        assert!(fault.certain(), "{fault:?}");
        assert_eq!(
            X87Plan::new(uses.iter().copied(), clobbers),
            Err(fault),
            "{uses:?} clobbering {clobbers:#b}"
        );
    }
}

/// The statements GCC 13.3 rejects at `-O0` and accepts at `-O2`, where
/// its allocator gives equal inputs one register and an `f` input a free
/// one: the faults are not certain, and a certain one is reported first.
/// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
#[test]
fn x87_plans_mark_the_rules_gccs_allocator_decides() {
    let nine: Vec<_> = (0..9).map(|operand| read(operand, X87Place::Any)).collect();
    let cases: &[(&[X87Use], u8, X87Fault)] = &[
        // `"t" (a), "t" (a)`.
        (&[read(0, TOP), read(1, TOP)], 0, X87Fault::SharedInput(1)),
        // `"=t" (r) : "f" (a)`.
        (
            &[written(0, 0), read(1, X87Place::Any)],
            0,
            X87Fault::FloatingInput(1),
        ),
        // Nine `f` inputs do not fit the eight registers.
        (&nine, 0, X87Fault::FloatingInput(0)),
    ];
    for &(uses, clobbers, fault) in cases {
        assert!(!fault.certain(), "{fault:?}");
        assert_eq!(
            X87Plan::new(uses.iter().copied(), clobbers),
            Err(fault),
            "{uses:?} clobbering {clobbers:#b}"
        );
    }
    // `"t" (a), "t" (a), "u" (b) : "st(1)"`: the popped register is not
    // the top whatever the allocator does.
    assert_eq!(
        X87Plan::new(
            [read(0, TOP), read(1, TOP), read(2, SECOND)].into_iter(),
            0b10
        ),
        Err(X87Fault::PoppedNotAtTop)
    );
}

/// The descriptor's plan reads its constraints and its per-register
/// clobbers; a statement without x87 operands has none.
#[test]
fn descriptors_plan_their_x87_operands() {
    let operand = |output, constraint, ty: Type| AsmOperand {
        output,
        early_clobber: false,
        constraint,
        ty,
        bytes: ty.bytes(),
    };
    let operands = [
        operand(true, AsmConstraint::X87(AsmConstraint::X87_TOP), Type::F80),
        operand(true, AsmConstraint::General(1), Type::I32),
        operand(
            false,
            AsmConstraint::X87(AsmConstraint::X87_SECOND),
            Type::F80,
        ),
        operand(false, AsmConstraint::Tied(0), Type::F80),
        operand(false, AsmConstraint::Tied(1), Type::I32),
        operand(false, AsmConstraint::X87(AsmConstraint::X87_ANY), Type::F64),
    ];
    let mut asm = InlineAsm {
        template:     "",
        operands:     &operands,
        clobbers:     AsmClobbers {
            x87: 0b10,
            ..AsmClobbers::default()
        },
        side_effects: false,
        jumps:        false,
    };
    let values = [0, 1, 2, 3, 4, 5].map(Value::new);
    let plan = asm.x87_plan(&values).unwrap().unwrap();
    assert_eq!(
        (plan.entry(), plan.exit(), plan.remaining(), plan.tied()),
        (&[3, 2, 5][..], &[0][..], 1, 1)
    );
    assert_eq!(plan.position(4), None);
    asm.clobbers.x87 = 1;
    assert_eq!(asm.x87_plan(&values), Some(Err(X87Fault::Impossible(0))));
    asm.operands = &operands[1..2];
    assert_eq!(asm.x87_plan(&values[1..2]), None);
}

/// `"t" (a), "t" (a)`: inputs of one value in one register share it, as
/// GCC gives equal inputs one register; inputs of two values do not.
#[test]
fn equal_x87_inputs_share_their_register() {
    let input = |constraint| AsmOperand {
        output:        false,
        early_clobber: false,
        constraint:    AsmConstraint::X87(constraint),
        ty:            Type::F64,
        bytes:         8,
    };
    let operands = [
        input(AsmConstraint::X87_TOP),
        input(AsmConstraint::X87_SECOND),
        input(AsmConstraint::X87_TOP),
        input(AsmConstraint::X87_ANY),
        input(AsmConstraint::X87_ANY),
    ];
    let asm = InlineAsm {
        template:     "",
        operands:     &operands,
        clobbers:     AsmClobbers::default(),
        side_effects: false,
        jumps:        false,
    };
    // Operands 0 and 2 are one value; so are the `f` inputs, which each
    // keep a register.
    let same = [7, 8, 7, 9, 9].map(Value::new);
    let plan = asm.x87_plan(&same).unwrap().unwrap();
    assert_eq!(plan.entry(), &[0, 1, 4, 3]);
    assert_eq!(
        [0, 1, 2, 3, 4].map(|index| asm.x87_shared(&same, index)),
        [0, 1, 0, 3, 4]
    );
    let different = [7, 8, 6, 9, 9].map(Value::new);
    assert_eq!(
        asm.x87_plan(&different),
        Some(Err(X87Fault::SharedInput(2)))
    );
}
