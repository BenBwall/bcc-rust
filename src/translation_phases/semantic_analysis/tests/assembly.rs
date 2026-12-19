//! GNU assembly statements inside functions: the location analysis picks
//! for each operand, the parsed template and clobbers it retains, and the
//! constraint, lvalue, constant and template diagnostics.
//! C99 §J.5.10, p. 514; PDF p. 526. GNU extension: GCC manual, "Extended
//! Asm".

use super::{
    super::assembly::AsmFault,
    *,
};

fn kinds(source: &str) -> Vec<SemanticErrorKind> {
    let mut kinds = Vec::new();
    with_source(source, |context, _| {
        kinds.extend(
            context
                .take_pending_errors()
                .iter()
                .filter_map(|e| match e {
                    | TranslationError::Semantic(e) => Some(e.kind),
                    | _ => None,
                }),
        );
    });
    kinds
}

/// Runs `check` on the facts of the only `asm` statement in `source`.
fn facts(source: &str, check: impl FnOnce(&AsmFacts<'_>, &SemanticTranslationUnit<'_>)) {
    with_source(source, |context, s| {
        assert_eq!(
            context.pending_error_count(),
            0,
            "{:?}",
            context.take_pending_errors()
        );
        let statements: Vec<_> = s.assembly.iter().collect();
        assert_eq!(statements.len(), 1, "{source}");
        check(statements[0], s);
    });
}

#[test]
fn operands_take_registers_memory_immediates_ties_and_flags() {
    facts(
        "int f(int x, int *p) { int r, z; __asm__(\"op %0 %1 %2 %3 %4 %5\" : \"=&r\"(r), \
         \"+m\"(*p), \"=@ccz\"(z) : \"g\"(5), \"0\"(x), \"a\"(x)); return r + z; }",
        |facts, _| {
            let kinds: Vec<_> = facts
                .operands
                .iter()
                .map(|operand| (operand.role, operand.kind, operand.early_clobber))
                .collect();
            assert_eq!(
                kinds,
                [
                    (
                        AsmRole::Output,
                        AsmOperandKind::Register(AsmRegisterClass::General(
                            AsmRegisterClass::ANY_GENERAL
                        )),
                        true
                    ),
                    (AsmRole::Update, AsmOperandKind::Memory, false),
                    (
                        AsmRole::Output,
                        AsmOperandKind::Flag(AsmCondition::named("z").unwrap()),
                        false
                    ),
                    (
                        AsmRole::Input,
                        AsmOperandKind::Immediate { symbolic: false },
                        false
                    ),
                    (AsmRole::Input, AsmOperandKind::Tied(0), false),
                    (
                        AsmRole::Input,
                        AsmOperandKind::Register(AsmRegisterClass::General(1)),
                        false
                    ),
                ]
            );
            assert!(
                !facts.volatile,
                "an asm with outputs is not implicitly volatile"
            );
        },
    );
}

/// `g` takes a register for a constant no instruction encodes as an
/// immediate, and memory for an aggregate; `i` takes an address constant.
/// GCC and Clang take a whole array as a memory output, though no
/// assignment may modify it; a const-qualified one stays read-only, which
/// GCC words as a read-only variable.
#[test]
fn arrays_are_memory_outputs() {
    for body in [
        "int a[4]; void f(void) { __asm__(\"\" : \"+m\"(a)); }",
        "struct s { short x, y; } p[2]; void f(void) { __asm__(\"\" : \"=m\"(p)); }",
        "int a[2][3]; void f(void) { __asm__(\"\" : \"+m\"(a[1])); }",
        "extern int a[]; void f(void) { __asm__(\"\" : \"=m\"(a)); }",
        "struct s { const int x; int y; } p[2]; void f(void) { __asm__(\"\" : \"+m\"(p)); }",
        "union u { const int x; int y; } p[2]; void f(void) { __asm__(\"\" : \"=m\"(p)); }",
    ] {
        assert_eq!(kinds(body), [], "{body}");
    }
    for body in [
        "const int c[2]; void f(void) { __asm__(\"\" : \"=m\"(c)); }",
        "const int c[2][3]; void f(void) { __asm__(\"\" : \"=m\"(c)); }",
        "typedef const int T[2]; T c; void f(void) { __asm__(\"\" : \"=m\"(c)); }",
        "struct s { const int x; } q; void f(void) { __asm__(\"\" : \"=m\"(q)); }",
        "const int c[2]; void f(void) { __asm__(\"\" : \"=r\"((c))); }",
    ] {
        assert_eq!(
            kinds(body),
            [SemanticErrorKind::InvalidAsm(AsmFault::ReadOnlyVariable)],
            "{body}"
        );
    }
    // GCC names only a variable as read-only.
    assert_eq!(
        kinds("const int c[2][2]; void f(void) { __asm__(\"\" : \"=m\"(c[1])); }"),
        [SemanticErrorKind::InvalidAsm(AsmFault::OutputLvalue)]
    );
}

/// An array, structure or union of 1, 2, 4 or 8 bytes takes a register
/// when its constraint allows no memory, as GCC and Clang move its bytes
/// as the integer of its size; with memory allowed it stays in memory, as
/// Clang keeps it. An array input decays to its address.
/// GNU extension: GCC manual, "Extended Asm".
#[test]
fn aggregates_take_registers_of_their_size() {
    let general =
        AsmOperandKind::Register(AsmRegisterClass::General(AsmRegisterClass::ANY_GENERAL));
    facts(
        "struct p { int x, y; }; void f(struct p q) { int a[2]; char b[4][1]; union { float f; } \
         u; __asm__(\"\" : \"=r\"(a), \"+x\"(b), \"=rm\"(q), \"+r\"(u) : \"r\"(q), \"r\"(a), \
         \"0\"(q), \"g\"(q)); }",
        |facts, _| {
            let kinds: Vec<_> = facts
                .operands
                .iter()
                .map(|operand| (operand.role, operand.kind))
                .collect();
            assert_eq!(
                kinds,
                [
                    (AsmRole::Output, general),
                    (
                        AsmRole::Update,
                        AsmOperandKind::Register(AsmRegisterClass::Sse)
                    ),
                    (AsmRole::Output, AsmOperandKind::Memory),
                    (AsmRole::Update, general),
                    (AsmRole::Input, general),
                    (AsmRole::Input, general),
                    (AsmRole::Input, AsmOperandKind::Tied(0)),
                    (AsmRole::Input, AsmOperandKind::Memory),
                ]
            );
        },
    );
}

/// An aggregate of another size in a register is GCC's "impossible
/// constraint", for an incomplete or empty one too; one of 16 bytes,
/// which GCC and Clang hold in two registers, is refused as `__int128`
/// is.
#[test]
fn aggregates_of_other_sizes_have_no_register() {
    for (body, expected) in [
        (
            "char a[3]; __asm__(\"\" : \"=r\"(a));",
            AsmFault::ImpossibleOutput,
        ),
        (
            "char a[3]; __asm__(\"\" : \"+x\"(a));",
            AsmFault::ImpossibleOutput,
        ),
        (
            "int a[0]; __asm__(\"\" : \"=a\"(a));",
            AsmFault::ImpossibleOutput,
        ),
        (
            "extern int e[]; __asm__(\"\" : \"=r\"(e));",
            AsmFault::ImpossibleOutput,
        ),
        (
            "char a[32]; __asm__(\"\" : \"=x\"(a));",
            AsmFault::ImpossibleOutput,
        ),
        (
            "struct { char c[3]; } s; __asm__(\"\" : \"=t\"(s));",
            AsmFault::ImpossibleOutput,
        ),
        (
            "struct { char c[3]; } s; __asm__(\"\" :: \"r\"(s));",
            AsmFault::ImpossibleInput,
        ),
        (
            "struct {} s; __asm__(\"\" :: \"a\"(s));",
            AsmFault::ImpossibleInput,
        ),
        (
            "int a[4]; __asm__(\"\" : \"=r\"(a));",
            AsmFault::OperandType,
        ),
        (
            "struct { int x[4]; } s; __asm__(\"\" :: \"x\"(s));",
            AsmFault::OperandType,
        ),
        (
            "struct { int x, y; } s; __asm__(\"\" : \"=t\"(s));",
            AsmFault::OperandType,
        ),
    ] {
        assert_eq!(
            kinds(&format!("void f(void) {{ {body} }}")),
            [SemanticErrorKind::InvalidAsm(expected)],
            "{body}"
        );
    }
    // Memory takes any size.
    for body in [
        "char a[3]; __asm__(\"\" : \"=rm\"(a));",
        "char a[32]; __asm__(\"\" : \"+g\"(a));",
        "struct { char c[3]; } s; __asm__(\"\" :: \"rm\"(s));",
    ] {
        assert_eq!(kinds(&format!("void f(void) {{ {body} }}")), [], "{body}");
    }
}

/// GCC refuses a string literal as an output ("read-only location used as
/// 'asm' output"); Clang takes it as a memory operand.
#[test]
fn string_literal_outputs_follow_each_compiler() {
    use crate::configuration::CompilerIdentity::{
        Clang,
        Gcc,
    };
    for body in [
        "void f(void) { __asm__(\"\" : \"=m\"(\"abc\")); }",
        "void f(void) { __asm__(\"\" : \"+m\"((\"abc\"))); }",
    ] {
        for (identity, expected) in [
            (
                Gcc,
                &[SemanticErrorKind::InvalidAsm(AsmFault::OutputLvalue)][..],
            ),
            (Clang, &[]),
        ] {
            let mut kinds = Vec::new();
            with_configuration(
                body,
                crate::configuration::CompilerConfiguration::default()
                    .with_compiler_identity(identity),
                |context, _| {
                    kinds.extend(
                        context
                            .take_pending_errors()
                            .iter()
                            .filter_map(|e| match e {
                                | TranslationError::Semantic(e) => Some(e.kind),
                                | _ => None,
                            }),
                    );
                },
            );
            assert_eq!(kinds, expected, "{identity:?} {body}");
        }
    }
}

#[test]
fn generic_constraints_follow_the_operand() {
    facts(
        "struct S { int a[4]; } s; int g(void); void f(void) { __asm__ volatile(\"\" :: \
         \"g\"(0x100000000LL), \"g\"(s), \"i\"(&s), \"i\"(g)); }",
        |facts, _| {
            let kinds: Vec<_> = facts.operands.iter().map(|operand| operand.kind).collect();
            assert_eq!(
                kinds,
                [
                    AsmOperandKind::Register(AsmRegisterClass::General(
                        AsmRegisterClass::ANY_GENERAL
                    )),
                    AsmOperandKind::Memory,
                    AsmOperandKind::Immediate { symbolic: true },
                    AsmOperandKind::Immediate { symbolic: true },
                ]
            );
            assert!(facts.volatile);
        },
    );
}

#[test]
fn templates_resolve_names_modifiers_labels_and_escapes() {
    facts(
        "void f(int x) { __asm__ goto(\"mov %k[v], %%eax{;|bad %9}%=\\n\\tjz %l1\" :: [v] \
         \"r\"(x) : \"cc\", \"memory\", \"%rcx\", \"xmm3\" : out); out: ; }",
        |facts, _| {
            assert_eq!(
                facts.template,
                [
                    AsmPiece::Text("mov "),
                    AsmPiece::Operand {
                        operand:  0,
                        modifier: Some(b'k'),
                    },
                    AsmPiece::Text(", "),
                    AsmPiece::Text("%"),
                    AsmPiece::Text("eax"),
                    AsmPiece::Text(";"),
                    AsmPiece::UniqueId,
                    AsmPiece::Text("\n\tjz "),
                    AsmPiece::Label(0),
                ]
            );
            assert_eq!(facts.jumps.len(), 1);
            assert!(facts.volatile, "asm goto is implicitly volatile");
            let clobbers = facts.clobbers;
            assert!(clobbers.flags && clobbers.memory);
            assert_eq!(clobbers.general, 1 << 1);
            assert_eq!(clobbers.sse, 1 << 3);
        },
    );
    // Basic assembly substitutes nothing.
    facts(
        "void f(void) { __asm__(\"movl %eax, %ebx\"); }",
        |facts, _| {
            assert_eq!(facts.template, [AsmPiece::Text("movl %eax, %ebx")]);
            assert!(facts.volatile);
        },
    );
}

#[test]
fn invalid_statements_name_their_fault() {
    let fault = |source: &str| {
        let kinds = kinds(source);
        assert_eq!(kinds.len(), 1, "{source}: {kinds:?}");
        let SemanticErrorKind::InvalidAsm(fault) = kinds[0] else {
            panic!("{source}: {kinds:?}");
        };
        fault
    };
    for (body, expected) in [
        ("__asm__(\"\" : \"r\"(r));", AsmFault::OutputModifier),
        ("__asm__(\"\" : \"=W\"(r));", AsmFault::OutputConstraint),
        ("__asm__(\"\" :: \"=r\"(x));", AsmFault::InputConstraint),
        ("__asm__(\"\" :: \"&r\"(x));", AsmFault::InputConstraint),
        ("__asm__(\"\" : \"=r\"(x + 1));", AsmFault::OutputLvalue),
        ("__asm__(\"\" : \"=r\"(c));", AsmFault::ReadOnlyVariable),
        ("__asm__(\"\" : \"=m\"(b.f));", AsmFault::OutputLvalue),
        ("__asm__(\"\" :: \"m\"(x + 1));", AsmFault::InputLvalue),
        ("__asm__(\"\" :: \"n\"(x));", AsmFault::ImmediateRequired),
        ("__asm__(\"\" :: \"i\"(&x));", AsmFault::ImmediateRequired),
        ("__asm__(\"\" :: \"I\"(32));", AsmFault::ImmediateRange),
        ("__asm__(\"\" :: \"K\"(-129));", AsmFault::ImmediateRange),
        ("__asm__(\"\" : \"=r\"(s));", AsmFault::OperandType),
        ("__asm__(\"\" : \"=r\"(w));", AsmFault::OperandType),
        ("__asm__(\"\" :: \"1\"(x) : );", AsmFault::TiedOperand),
        ("__asm__(\"\" : \"=r\"(r) : \"0\"(w));", AsmFault::TiedType),
        (
            "__asm__(\"\" : \"=r\"(r) : \"0\"(1.0));",
            AsmFault::TiedType,
        ),
        ("__asm__(\"\" ::: \"rfoo\");", AsmFault::UnknownRegister),
        (
            "__asm__(\"\" : \"=a\"(r) :: \"eax\");",
            AsmFault::ClobberConflict,
        ),
        ("__asm__(\"%\" : \"=r\"(r));", AsmFault::Escape),
        ("__asm__(\"%#\" : \"=r\"(r));", AsmFault::Escape),
        ("__asm__(\"%1\" : \"=r\"(r));", AsmFault::OperandNumber),
        ("__asm__(\"%[none]\" : \"=r\"(r));", AsmFault::OperandName),
        ("__asm__(\"%y0\" : \"=r\"(r));", AsmFault::Modifier),
        (
            "__asm__(\"\" : [a] \"=r\"(r), [a] \"=r\"(r));",
            AsmFault::DuplicateName,
        ),
        ("__asm__(L\"nop\");", AsmFault::WideString),
    ] {
        let source = format!(
            "struct S {{ int a[4]; }} s; struct B {{ int f: 3; }} b; const int c = 1;\nint f(int \
             x) {{ int r; __int128 w; {body} return r; }}"
        );
        assert_eq!(fault(&source), expected, "{body}");
    }
}

/// An `asm goto` label is a jump: it must exist and must not enter the
/// scope of a variably modified object.
/// C99: §6.8.6.1p1, p. 137; PDF p. 149.
#[test]
fn goto_labels_are_checked_as_jumps() {
    assert_eq!(
        kinds("void f(void) { __asm__ goto(\"\" :::: nowhere); }"),
        [SemanticErrorKind::UndefinedLabel]
    );
    assert_eq!(
        kinds("void f(int n) { __asm__ goto(\"\" :::: in); { int a[n]; in: a[0] = 0; } }"),
        [SemanticErrorKind::JumpIntoVariableScope]
    );
    assert_eq!(
        kinds("void f(int x) { __asm__ goto(\"jmp %l[b]\" :::: a, b); a: b: ; }"),
        []
    );
}

/// Each goto label has its own jump, in label order.
#[test]
fn goto_jumps_follow_the_labels_in_order() {
    with_source(
        "void f(void) { __asm__ goto(\"\" :::: second, first); first: ; second: ; }",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            let facts = s.assembly.iter().next().expect("the asm is retained");
            let labels: Vec<_> = facts
                .jumps
                .iter()
                .map(|jump| match s.control.jumps[jump.0].target {
                    | ControlTarget::Label(label) => {
                        let definition = s.control.labels[label.0]
                            .definition
                            .expect("the label is defined");
                        let crate::translation_phases::parsing::syntax::StatementType::Label(
                            name,
                            _,
                        ) = definition.kind
                        else {
                            panic!("a label definition is a labeled statement");
                        };
                        String::from(context.string_cache.at(name.name))
                    },
                    | _ => panic!("an asm goto jump reaches a label"),
                })
                .collect();
            assert_eq!(labels, ["second", "first"]);
        },
    );
}

/// One alternative column is chosen for the whole statement: `=a,b` and
/// `=b,a` take `%rax` and `%rbx` together, never one register twice, and
/// an aggregate input moves every operand to the memory column.
/// GNU extension: GCC manual, "Multiple Alternative Constraints".
#[test]
fn alternatives_are_chosen_for_the_whole_statement() {
    facts(
        "void f(void) { int x, y; __asm__(\"\" : \"=a,b\"(x), \"=b,a\"(y)); }",
        |facts, _| {
            let kinds: Vec<_> = facts.operands.iter().map(|operand| operand.kind).collect();
            assert_eq!(
                kinds,
                [
                    AsmOperandKind::Register(AsmRegisterClass::General(1)),
                    AsmOperandKind::Register(AsmRegisterClass::General(1 << 3)),
                ]
            );
        },
    );
    facts(
        "struct S { int a[4]; } s; void f(void) { int x; __asm__(\"\" : \"=r,m\"(x) : \
         \"r,m\"(s)); }",
        |facts, _| {
            let kinds: Vec<_> = facts.operands.iter().map(|operand| operand.kind).collect();
            assert_eq!(kinds, [AsmOperandKind::Memory, AsmOperandKind::Memory]);
        },
    );
    for (body, expected) in [
        (
            "__asm__(\"\" : \"=r,m\"(x) : \"r\"(x));",
            AsmFault::Alternatives,
        ),
        // The tied output is in memory in the only alternative.
        (
            "__asm__(\"\" : \"=m\"(x) : \"0\"(x));",
            AsmFault::TiedOperand,
        ),
        ("__asm__(\"\" : \"=r,\"(x));", AsmFault::OutputConstraint),
    ] {
        let kinds = kinds(&format!("void f(void) {{ int x; {body} }}"));
        assert_eq!(kinds, [SemanticErrorKind::InvalidAsm(expected)], "{body}");
    }
}

/// GCC numbers the input each `+` output reads after the written inputs,
/// and the goto labels after those: with one `+r` output the first label
/// is `%l2`, and `%1` names the output again.
#[test]
fn update_outputs_count_twice_before_goto_labels() {
    facts(
        "void f(int x) { __asm__ goto(\"%1 %l2\" : \"+r\"(x) ::: out); out: ; }",
        |facts, _| {
            assert_eq!(
                facts.template,
                [
                    AsmPiece::Operand {
                        operand:  0,
                        modifier: None,
                    },
                    AsmPiece::Text(" "),
                    AsmPiece::Label(0),
                ]
            );
        },
    );
    assert_eq!(
        kinds("void f(int x) { __asm__ goto(\"%l1\" : \"+r\"(x) ::: out); out: ; }"),
        [SemanticErrorKind::InvalidAsm(AsmFault::OperandNumber)]
    );
}

/// Every goto label is checked, not only the first.
/// C99: §6.8.6.1p1, p. 137; PDF p. 149.
#[test]
fn every_goto_label_is_checked_for_variably_modified_scopes() {
    assert_eq!(
        kinds("void f(int n) { __asm__ goto(\"\" :::: ok, in); ok: { int a[n]; in: a[0] = 0; } }"),
        [SemanticErrorKind::JumpIntoVariableScope]
    );
}

/// `%z` writes the suffix of each operand's own mode, as GCC does: the C
/// type, not the register class (an `int` in an SSE register is `l`, a
/// `float` in a general one `s`), `s`, `l` and `t` for the floating types,
/// and the byte size of an aggregate memory operand; a symbol address is
/// `q`. GNU extension: GCC manual, "x86 Operand Modifiers", `z`.
#[test]
fn size_suffixes_follow_the_source_mode() {
    let suffixes = |body: &str| {
        let mut texts = Vec::new();
        facts(
            &format!(
                "struct S {{ int x; }}; struct B {{ char c; }}; int g;\nvoid f(int i, float r, \
                 double d, long double t, struct S *s, struct B *b) {{ {body} }}"
            ),
            |facts, _| {
                assert!(
                    facts.template.iter().all(|piece| !matches!(
                        piece,
                        AsmPiece::Operand {
                            modifier: Some(b'z'),
                            ..
                        }
                    )),
                    "{body}"
                );
                texts.extend(facts.template.iter().filter_map(|piece| match piece {
                    | AsmPiece::Text(text) => Some(String::from(*text)),
                    | _ => None,
                }));
            },
        );
        texts.concat()
    };
    for (body, expected) in [
        ("__asm__(\"z%z0\" :: \"x\"(i));", "zl"),
        ("__asm__(\"z%z0\" :: \"r\"(r));", "zs"),
        ("__asm__(\"fld%z0\" :: \"m\"(r));", "flds"),
        ("__asm__(\"fld%z0\" :: \"m\"(d));", "fldl"),
        ("__asm__(\"fld%z0\" :: \"m\"(t));", "fldt"),
        ("__asm__(\"inc%z0\" : \"+m\"(*s));", "incl"),
        ("__asm__(\"inc%z0\" : \"+m\"(*b));", "incb"),
        ("__asm__(\"z%z0\" :: \"i\"(&g));", "zq"),
        ("int a[2]; __asm__(\"z%z0\" : \"=r\"(a));", "zq"),
        (
            "char a[2]; __asm__(\"z%z0\" :: \"r\"(*(struct { char c[2]; } *)a));",
            "zw",
        ),
    ] {
        assert_eq!(suffixes(body), expected, "{body}");
    }
}

/// `%z` has no suffix for a numeric constant, a flag output or an object
/// of another size: GCC's "invalid operand type used with operand code
/// 'z'".
#[test]
fn size_suffixes_without_a_mode_are_errors() {
    for body in [
        "__asm__(\"z%z0\" :: \"i\"(1));",
        "int e; __asm__(\"z%z0\" : \"=@ccz\"(e));",
        "struct T { char c[3]; } t; __asm__(\"z%z0\" :: \"m\"(t));",
        "_Complex float c; __asm__(\"z%z0\" :: \"m\"(c));",
    ] {
        assert_eq!(
            kinds(&format!("void f(void) {{ {body} }}")),
            [SemanticErrorKind::InvalidAsm(AsmFault::SizeModifier)],
            "{body}"
        );
    }
}

/// Of a `{att|intel}` group only the AT&T alternative is kept and checked,
/// as GCC writes AT&T syntax: GCC 15.2 accepts this statement, whose Intel
/// arm's `%z1` on an immediate would be an error in AT&T syntax.
/// GNU extension: GCC manual, "Extended Asm", "Multiple assembler
/// dialects in asm templates".
#[test]
fn only_the_att_dialect_alternative_is_checked() {
    facts(
        "void f(int x) { __asm__(\"{addl %1, %0|add %0, %z1%1}\" : \"+r\"(x) : \"i\"(1)); }",
        |facts, _| {
            assert_eq!(
                facts.template,
                [
                    AsmPiece::Text("addl "),
                    AsmPiece::Operand {
                        operand:  1,
                        modifier: None,
                    },
                    AsmPiece::Text(", "),
                    AsmPiece::Operand {
                        operand:  0,
                        modifier: None,
                    },
                ]
            );
        },
    );
    for template in ["{a|b", "{a{b}|c}", "{a|b{c}}"] {
        assert_eq!(
            kinds(&format!("void f(void) {{ __asm__(\"{template}\" ::); }}")),
            [SemanticErrorKind::InvalidAsm(AsmFault::Dialect)],
            "{template}"
        );
    }
}

/// The errors a `register` local's assembler label gets under `identity`.
fn register_variable_kinds(
    identity: crate::configuration::CompilerIdentity,
    label: &str,
) -> Vec<SemanticErrorKind> {
    let source =
        format!("long f(long v) {{ register long x __asm__(\"{label}\") = v; return x; }}");
    let mut kinds = Vec::new();
    with_configuration(
        &source,
        crate::configuration::CompilerConfiguration::default().with_compiler_identity(identity),
        |context, _| {
            kinds.extend(
                context
                    .take_pending_errors()
                    .iter()
                    .filter_map(|e| match e {
                        | TranslationError::Semantic(e) => Some(e.kind),
                        | _ => None,
                    }),
            );
        },
    );
    kinds
}

/// GNU local register variables name a register each compiler knows:
/// GCC takes `sil`-`bpl` and the extended registers by their 64-bit names,
/// Clang `r8d`-`r15b` but not `sil`-`bpl`; both take numbers in GCC's x86
/// table and reject anything else.
#[test]
fn register_variable_names_follow_each_compiler() {
    use crate::configuration::CompilerIdentity::{
        Clang,
        Gcc,
    };
    for label in [
        "rdi", "%rdi", "edi", "di", "ah", "r8", "r15", "7", "xmm1", "mm0", "st", "st(1)",
    ] {
        for identity in [Gcc, Clang] {
            assert_eq!(
                register_variable_kinds(identity, label),
                [],
                "{identity:?} {label}"
            );
        }
    }
    for label in ["sil", "dil", "spl", "bpl"] {
        assert_eq!(register_variable_kinds(Gcc, label), [], "{label}");
        assert_eq!(
            register_variable_kinds(Clang, label),
            [SemanticErrorKind::UnknownRegisterName],
            "{label}"
        );
    }
    for label in ["r8d", "r15b", "%r8w"] {
        assert_eq!(register_variable_kinds(Clang, label), [], "{label}");
        assert_eq!(
            register_variable_kinds(Gcc, label),
            [SemanticErrorKind::InvalidRegisterName],
            "{label}"
        );
    }
    for label in ["foo", "rip", "%", "r08", "R8", "eflags", "cs", "200"] {
        assert_eq!(
            register_variable_kinds(Gcc, label),
            [SemanticErrorKind::InvalidRegisterName],
            "{label}"
        );
        assert_eq!(
            register_variable_kinds(Clang, label),
            [SemanticErrorKind::UnknownRegisterName],
            "{label}"
        );
    }
    for label in ["r16", "xmm16", "k1"] {
        assert_eq!(
            register_variable_kinds(Gcc, label),
            [SemanticErrorKind::InaccessibleRegister],
            "{label}"
        );
        assert_eq!(register_variable_kinds(Clang, label), [], "{label}");
    }
    assert_eq!(
        register_variable_kinds(Gcc, "flags"),
        [SemanticErrorKind::RegisterNotGeneral]
    );
    // Without `register`, the label of an automatic object is ignored.
    assert_eq!(
        kinds("long f(long v) { long x __asm__(\"foo\") = v; return x; }"),
        []
    );
}

/// An operand in a local register variable whose register the statement
/// also clobbers is rejected, as GCC and Clang reject it.
#[test]
fn register_variable_operands_conflict_with_their_clobbers() {
    assert_eq!(
        kinds(
            "long f(long v) { register long x __asm__(\"rbx\") = v; long y; __asm__(\"mov %1, \
             %0\" : \"=r\"(y) : \"r\"(x) : \"rbx\"); return y; }"
        ),
        [SemanticErrorKind::InvalidAsm(
            AsmFault::RegisterVariableClobbered
        )]
    );
    assert_eq!(
        kinds(
            "long f(long v) { register long x __asm__(\"rbx\") = v; long y; __asm__(\"mov %1, \
             %0\" : \"=r\"(y) : \"r\"(x) : \"rcx\"); return y; }"
        ),
        []
    );
}

/// An operand of a linked object that a later declaration makes a global
/// register variable conflicts with a clobber of its register all the
/// same (GCC 13.3), and an input tied to an output is a local register
/// variable's register for GCC but not for Clang 18.
#[test]
fn register_variable_clobbers_are_checked_late_and_through_ties() {
    use SemanticErrorKind as K;

    use crate::configuration::CompilerIdentity::{
        Clang,
        Gcc,
    };
    let conflict = [K::InvalidAsm(AsmFault::RegisterVariableClobbered)];
    for (body, register, expected) in [
        (
            "__asm__(\"nop\" : : \"r\"(x) : \"r12\");",
            "r12",
            &conflict[..],
        ),
        (
            "long out; __asm__(\"incq %0\" : \"=r\"(out) : \"0\"(x) : \"r12\");",
            "r12",
            &conflict,
        ),
        ("__asm__(\"nop\" : : \"r\"(x) : \"r12\");", "r13", &[]),
        ("__asm__(\"nop\" : : \"r\"(x) : \"cc\");", "r12", &[]),
    ] {
        let source = format!(
            "extern long x; void f(void) {{ {body} }} register long x __asm__(\"{register}\");"
        );
        assert_eq!(file_scope_kinds(Gcc, &source), expected, "{source}");
    }
    // No register declaration follows: an ordinary object.
    assert_eq!(
        file_scope_kinds(
            Gcc,
            "extern long x; void f(void) { __asm__(\"nop\" : : \"r\"(x) : \"r12\"); }"
        ),
        []
    );
    let tied = "long f(long v) { register long t __asm__(\"r12\") = v; long out; __asm__(\"incq \
                %0\" : \"=r\"(out) : \"0\"(t) : \"r12\"); return out; }";
    assert_eq!(file_scope_kinds(Gcc, tied), conflict);
    assert_eq!(file_scope_kinds(Clang, tied), []);
}

/// The diagnostics a file-scope `source` gets under `identity`.
fn file_scope_kinds(
    identity: crate::configuration::CompilerIdentity,
    source: &str,
) -> Vec<SemanticErrorKind> {
    let mut kinds = Vec::new();
    with_configuration(
        source,
        crate::configuration::CompilerConfiguration::default().with_compiler_identity(identity),
        |context, _| {
            kinds.extend(
                context
                    .take_pending_errors()
                    .iter()
                    .filter_map(|e| match e {
                        | TranslationError::Semantic(e) => Some(e.kind),
                        | _ => None,
                    }),
            );
        },
    );
    kinds
}

/// GNU global register variables as `gcc -m64` 13.3 checks them: any
/// register a variable can live in, with a warning where a call may change
/// it or two variables share it, no initializer and no x87 register; a
/// later `register` declaration without a label is the same variable.
/// GNU extension: GCC manual, "Global Register Variables".
#[test]
fn gcc_takes_global_register_variables_in_any_register() {
    use SemanticErrorKind as K;

    use crate::configuration::CompilerIdentity::Gcc;
    for (source, expected) in [
        ("register long x __asm__(\"r15\");", &[][..]),
        ("register long x __asm__(\"%rbx\");", &[]),
        ("register char x __asm__(\"r12\");", &[]),
        ("register void (*x)(void) __asm__(\"r13\");", &[]),
        ("register double x __asm__(\"r14\");", &[]),
        ("register struct { long a; } x __asm__(\"r15\");", &[]),
        ("register long x __asm__(\"rsp\");", &[]),
        ("register long x __asm__(\"rbp\");", &[]),
        ("register long x __asm__(\"r15\"); register long x;", &[]),
        (
            "register long x __asm__(\"r15\"); register long x __asm__(\"r14\");",
            &[],
        ),
        (
            "register long x __asm__(\"r15\"); void f(void) { extern long x; x = 1; }",
            &[],
        ),
        (
            "int f(void) { return 1; } register long x __asm__(\"r15\");",
            &[],
        ),
        (
            "register long x __asm__(\"rax\");",
            &[K::GlobalRegisterCallClobbered],
        ),
        (
            "register long x __asm__(\"rdi\");",
            &[K::GlobalRegisterCallClobbered],
        ),
        (
            "register double x __asm__(\"xmm15\");",
            &[K::GlobalRegisterCallClobbered],
        ),
        (
            "register __int128 x __asm__(\"r15\");",
            &[K::GlobalRegisterCallClobbered],
        ),
        (
            "register long x __asm__(\"r15\"); register long y __asm__(\"r15\");",
            &[K::GlobalRegisterShared],
        ),
        (
            "register long x __asm__(\"r15\") = 3;",
            &[K::GlobalRegisterInitializer],
        ),
        (
            "register long double x __asm__(\"st\");",
            &[K::GlobalRegisterStack],
        ),
        (
            "register long x __asm__(\"nope\");",
            &[K::InvalidRegisterName],
        ),
        (
            "register long x __asm__(\"r15d\");",
            &[K::InvalidRegisterName],
        ),
        (
            "register long x __asm__(\"flags\");",
            &[K::RegisterNotGeneral],
        ),
        (
            "register long x __asm__(\"k1\");",
            &[K::InaccessibleRegister],
        ),
        ("register long x;", &[K::InvalidStorage]),
    ] {
        assert_eq!(file_scope_kinds(Gcc, source), expected, "{source}");
    }
    // The variable has no address, as a memory operand or otherwise.
    assert_eq!(
        file_scope_kinds(
            Gcc,
            "register long x __asm__(\"r15\"); long *f(void) { return &x; }"
        ),
        [K::InvalidAddressOperand]
    );
}

/// Every declaration of a global register variable is the variable: GCC
/// reads the register through a later `extern long x;`, a `long x;` and a
/// block-scope `extern`, so none of them gives it an address or a memory
/// operand (GCC 13.3 reports an internal error for `&x` there), and an
/// operand in its register conflicts with a clobber of the register.
#[test]
fn every_declaration_of_a_global_register_variable_is_the_register() {
    use SemanticErrorKind as K;

    use crate::configuration::CompilerIdentity::Gcc;
    const X: &str = "register long x __asm__(\"r12\");";
    for (rest, expected) in [
        ("extern long x; long f(void) { return x; }", &[][..]),
        ("long x; long f(void) { return x; }", &[]),
        ("extern long x; long *p = &x;", &[K::InvalidAddressOperand]),
        (
            "extern long x; long *f(void) { return &x; }",
            &[K::InvalidAddressOperand],
        ),
        (
            "long x; long *f(void) { return &x; }",
            &[K::InvalidAddressOperand],
        ),
        (
            "long *f(void) { extern long x; return &x; }",
            &[K::InvalidAddressOperand],
        ),
        (
            "extern long x; void f(void) { __asm__(\"incq %0\" : \"+m\"(x)); }",
            &[K::InvalidAsm(AsmFault::OutputLvalue)],
        ),
        (
            "void f(void) { __asm__(\"incq %0\" : \"+r\"(x) : : \"r12\"); }",
            &[K::InvalidAsm(AsmFault::RegisterVariableClobbered)],
        ),
        (
            "void f(void) { __asm__(\"nop\" : : \"r\"(x) : \"r12\"); }",
            &[K::InvalidAsm(AsmFault::RegisterVariableClobbered)],
        ),
        (
            "extern long x; void f(void) { __asm__(\"nop\" : : \"r\"((x)) : \"r12\"); }",
            &[K::InvalidAsm(AsmFault::RegisterVariableClobbered)],
        ),
        // An input tied to an output is the variable too.
        (
            "long f(void) { long out; __asm__(\"incq %0\" : \"=r\"(out) : \"0\"(x) : \"r12\"); \
             return out; }",
            &[K::InvalidAsm(AsmFault::RegisterVariableClobbered)],
        ),
        // Another register's clobber, and a clobber without the operand.
        (
            "void f(void) { __asm__(\"incq %0\" : \"+r\"(x) : : \"r13\"); }",
            &[],
        ),
        ("void f(void) { __asm__(\"nop\" : : : \"r12\"); }", &[]),
    ] {
        let source = format!("{X} {rest}");
        assert_eq!(file_scope_kinds(Gcc, &source), expected, "{source}");
    }
}

/// Windows preserves `%rsi` and `%rdi` across calls, so GCC does not warn
/// about them there.
#[test]
fn the_call_clobbered_warning_follows_the_target() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let mut kinds = Vec::new();
    with_configuration(
        "register long x __asm__(\"rsi\"); register long y __asm__(\"r10\");",
        CompilerConfiguration::default()
            .with_compiler_identity(CompilerIdentity::Gcc)
            .with_target(crate::target::Target::WindowsGnu),
        |context, _| {
            kinds.extend(
                context
                    .take_pending_errors()
                    .iter()
                    .filter_map(|e| match e {
                        | TranslationError::Semantic(e) => Some((e.kind, e.name)),
                        | _ => None,
                    }),
            );
        },
    );
    assert_eq!(kinds.len(), 1, "{kinds:?}");
    assert_eq!(kinds[0].0, SemanticErrorKind::GlobalRegisterCallClobbered);
}

/// The bundled Clang 23 reserves only the stack and frame pointers on
/// x86-64, under their 64- and 32-bit names, for an integer or a pointer
/// of the register's size; it ignores an initializer.
#[test]
fn clang_takes_global_register_variables_in_reserved_registers_only() {
    use SemanticErrorKind as K;

    use crate::configuration::CompilerIdentity::Clang;
    for (source, expected) in [
        ("register long x __asm__(\"rsp\");", &[][..]),
        ("register long *x __asm__(\"rbp\");", &[]),
        ("register int x __asm__(\"esp\");", &[]),
        ("register enum { A } x __asm__(\"ebp\");", &[]),
        ("register long x __asm__(\"rsp\") = 0;", &[]),
        (
            "register long x __asm__(\"r15\");",
            &[K::GlobalRegisterUnsuitable],
        ),
        (
            "register long x __asm__(\"rbx\");",
            &[K::GlobalRegisterUnsuitable],
        ),
        (
            "register long x __asm__(\"sp\");",
            &[K::GlobalRegisterUnsuitable],
        ),
        (
            "register long x __asm__(\"st\");",
            &[K::GlobalRegisterUnsuitable],
        ),
        (
            "register double x __asm__(\"r15\");",
            &[K::GlobalRegisterUnsuitable, K::GlobalRegisterType],
        ),
        (
            "register struct { long a; } x __asm__(\"rsp\");",
            &[K::GlobalRegisterType],
        ),
        ("register int x __asm__(\"rsp\");", &[K::GlobalRegisterSize]),
        (
            "register _Bool x __asm__(\"rsp\");",
            &[K::GlobalRegisterSize],
        ),
        (
            "register long x __asm__(\"nope\");",
            &[K::UnknownRegisterName],
        ),
        (
            "register long x __asm__(\"spl\");",
            &[K::UnknownRegisterName],
        ),
        (
            "register long x __asm__(\"rsp\"); register long x;",
            &[K::InvalidStorage],
        ),
        ("register long x;", &[K::InvalidStorage]),
    ] {
        assert_eq!(file_scope_kinds(Clang, source), expected, "{source}");
    }
}

/// GCC checks the x87 operands (`t`, `u`, `f`) against its register-stack
/// rules; Clang's front end takes each statement. The errors are those GCC
/// 13.3 reports at `-O0` and at `-O2`; a statement it accepts at either
/// level is accepted.
/// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
#[test]
fn x87_operands_follow_gccs_stack_rules() {
    use crate::configuration::CompilerIdentity::{
        Clang,
        Gcc,
    };
    let cases: &[(&str, Option<AsmFault>)] = &[
        ("\"fsqrt\" : \"=t\"(r) : \"0\"(a)", None),
        ("\"fabs\" : \"+t\"(r)", None),
        (
            "\"fpatan\" : \"=t\"(r) : \"0\"(a), \"u\"(b) : \"st(1)\"",
            None,
        ),
        ("\"fscale\" : \"=t\"(r) : \"0\"(a), \"u\"(b)", None),
        (
            "\"fucomip %%st(1), %%st\" : : \"t\"(a), \"u\"(b) : \"st\"",
            None,
        ),
        ("\"fucomi %%st(1), %%st\" : : \"u\"(a), \"t\"(b)", None),
        ("\"fld1; fldz\" : \"=t\"(r), \"=u\"(s)", None),
        ("\"fxch\" : \"=t\"(r), \"=u\"(s) : \"0\"(a), \"1\"(a)", None),
        ("\"fld %1\" : \"=&t\"(r) : \"f\"(a)", None),
        ("\"fadd %2, %0\" : \"=t\"(r) : \"0\"(a), \"f\"(b)", None),
        ("\"fadd %1, %0\" : \"+t\"(r) : \"f\"(b)", None),
        ("\"\" : : \"f\"(a) : \"st\"", None),
        ("\"\" : : \"t\"(a) : \"st(1)\"", None),
        (
            "\"\" : \"=t\"(r) : \"0\"(a), \"u\"(b) : \"st(2)\", \"st(7)\"",
            None,
        ),
        ("\"fld1\" : \"=f\"(r)", Some(AsmFault::X87OutputClass)),
        ("\"fabs\" : \"+f\"(r)", Some(AsmFault::X87OutputClass)),
        (
            "\"fsqrt\" : \"=t\"(r) : \"0\"(a) : \"st\"",
            Some(AsmFault::X87Impossible),
        ),
        (
            "\"fabs\" : \"+t\"(r) : : \"st\"",
            Some(AsmFault::X87Impossible),
        ),
        (
            "\"\" : \"=&t\"(r) : \"t\"(a)",
            Some(AsmFault::X87Impossible),
        ),
        // GCC's allocator decides these: errors at `-O0`, accepted at
        // `-O2` when it proves the inputs equal or finds the `f` input
        // another register.
        ("\"\" : : \"t\"(a), \"t\"(a)", None),
        ("\"\" : : \"t\"(a), \"t\"(b)", None),
        ("\"fld %1\" : \"=t\"(r) : \"f\"(a)", None),
        ("\"\" : \"=t\"(r), \"=t\"(s)", Some(AsmFault::X87Impossible)),
        ("\"fld1\" : \"=u\"(r)", Some(AsmFault::X87Outputs)),
        (
            "\"\" : \"=u\"(r) : \"0\"(a), \"t\"(b)",
            Some(AsmFault::X87Outputs),
        ),
        (
            "\"\" : : \"t\"(a), \"u\"(b) : \"st(1)\"",
            Some(AsmFault::X87Popped),
        ),
        (
            "\"\" : \"=t\"(r), \"=u\"(s) : \"1\"(a)",
            Some(AsmFault::X87Popped),
        ),
        ("\"\" : : \"u\"(b)", Some(AsmFault::X87Used)),
        (
            "\"fsqrt\" : \"=t\"(r) : \"t\"(a)",
            Some(AsmFault::X87EarlyClobber),
        ),
        (
            "\"\" : \"=t\"(r), \"=u\"(s) : \"0\"(a), \"u\"(b)",
            Some(AsmFault::X87EarlyClobber),
        ),
    ];
    for &(statement, fault) in cases {
        let body = format!(
            "double f(double a, long double b) {{ double r = a, s = 1; __asm__({statement}); \
             return r + s; }}"
        );
        for identity in [Gcc, Clang] {
            let mut kinds = Vec::new();
            with_configuration(
                &body,
                crate::configuration::CompilerConfiguration::default()
                    .with_compiler_identity(identity),
                |context, _| {
                    kinds.extend(
                        context
                            .take_pending_errors()
                            .iter()
                            .filter_map(|e| match e {
                                | TranslationError::Semantic(e) => Some(e.kind),
                                | _ => None,
                            }),
                    );
                },
            );
            let expected: Vec<_> = fault
                .filter(|_| identity == Gcc)
                .map(SemanticErrorKind::InvalidAsm)
                .into_iter()
                .collect();
            assert_eq!(kinds, expected, "{identity:?} {statement}");
        }
    }
}

/// An alternative whose x87 operands break a register-stack rule is passed
/// over for one that fits, under both identities: GCC 13.3 and Clang 23
/// store through the memory output of `"=t,m" (s) : "t,t" (a) : "st"`,
/// whose first alternative puts the output in the clobbered `%st`. With no
/// alternative that fits, the first is taken and GCC's error reported.
/// GNU extension: GCC manual, "Multiple Alternative Constraints".
#[test]
fn x87_stack_rules_choose_among_alternatives() {
    use crate::configuration::CompilerIdentity::{
        Clang,
        Gcc,
    };
    let function = |statement: &str| {
        format!("double f(double a) {{ double s = a; __asm__({statement}); return s; }}")
    };
    let errors = |source: &str, identity| {
        let mut kinds = Vec::new();
        with_configuration(
            source,
            crate::configuration::CompilerConfiguration::default().with_compiler_identity(identity),
            |context, _| {
                kinds.extend(
                    context
                        .take_pending_errors()
                        .iter()
                        .filter_map(|e| match e {
                            | TranslationError::Semantic(e) => Some(e.kind),
                            | _ => None,
                        }),
                );
            },
        );
        kinds
    };
    for (statement, output) in [
        // The clobbered `%st` cannot hold the output.
        (
            "\"fstpl %0\" : \"=t,m\"(s) : \"t,t\"(a) : \"st\"",
            AsmOperandKind::Memory,
        ),
        // The second alternative is not preferred when the first fits.
        (
            "\"fsqrt\" : \"=t,m\"(s) : \"0,t\"(a)",
            AsmOperandKind::Register(AsmRegisterClass::Other(b't')),
        ),
        // A rule GCC's allocator decides ranks below a fitting alternative
        // and above a certain fault.
        (
            "\"fstl %0\" : \"=u,t,m\"(s) : \"t,f,t\"(a)",
            AsmOperandKind::Memory,
        ),
        (
            "\"fld %1\" : \"=u,t\"(s) : \"t,f\"(a)",
            AsmOperandKind::Register(AsmRegisterClass::Other(b't')),
        ),
    ] {
        let source = function(statement);
        for identity in [Gcc, Clang] {
            assert_eq!(errors(&source, identity), [], "{identity:?} {statement}");
        }
        facts(&source, |facts, _| {
            assert_eq!(facts.operands[0].kind, output, "{statement}");
        });
    }
    let source = function("\"fsqrt\" : \"=t,t\"(s) : \"0,t\"(a) : \"st\"");
    assert_eq!(
        errors(&source, Gcc),
        [SemanticErrorKind::InvalidAsm(AsmFault::X87Impossible)]
    );
    assert_eq!(errors(&source, Clang), []);
}

/// Each `st(N)` clobber names its own register; `st` is `%st(0)`.
#[test]
fn x87_clobbers_keep_their_registers() {
    facts(
        "void f(void) { __asm__(\"\" : : : \"st\", \"%st(2)\", \"st(7)\"); }",
        |facts, _| assert_eq!(facts.clobbers.x87, 0b1000_0101),
    );
    assert_eq!(
        kinds("void f(void) { __asm__(\"\" : : : \"st(8)\"); }"),
        [SemanticErrorKind::InvalidAsm(AsmFault::UnknownRegister)]
    );
}

/// A clobber may name a register by its index in the compiler's own x86
/// register table (mbedTLS 3.6's AES-NI key expansion clobbers `"0"`,
/// `%rax`). GCC and Clang share the table's first eighteen entries and
/// number the rest differently; each identity reads its compiler's numbers,
/// and a number past the table, or of a register no clobber name reaches,
/// is no register, as before.
#[test]
fn clobbers_name_registers_by_their_number_in_each_compilers_table() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity::{
            self,
            Clang,
            Gcc,
        },
    };
    let clobbers = |identity: CompilerIdentity, name: &str| {
        let source = format!("void f(void) {{ __asm__(\"\" : : : \"{name}\"); }}");
        let mut result = None;
        with_configuration(
            &source,
            CompilerConfiguration::default().with_compiler_identity(identity),
            |context, s| {
                result = (context.pending_error_count() == 0)
                    .then(|| s.assembly.iter().next().map(|facts| facts.clobbers))
                    .flatten();
                drop(context.take_pending_errors());
            },
        );
        result
    };
    let general = |register: u16| AsmClobbers {
        general: 1 << register,
        ..AsmClobbers::default()
    };
    let sse = |register: u32| AsmClobbers {
        sse: 1 << register,
        ..AsmClobbers::default()
    };
    let flags = AsmClobbers {
        flags: true,
        ..AsmClobbers::default()
    };
    for identity in [Gcc, Clang] {
        // `ax`, `dx`, `cx`, `sp`, `st(1)`, `flags`.
        assert_eq!(clobbers(identity, "0"), Some(general(0)), "{identity:?}");
        assert_eq!(clobbers(identity, "1"), Some(general(2)), "{identity:?}");
        assert_eq!(clobbers(identity, "2"), Some(general(1)), "{identity:?}");
        assert_eq!(clobbers(identity, "7"), Some(general(4)), "{identity:?}");
        assert_eq!(
            clobbers(identity, "9"),
            Some(AsmClobbers {
                x87: 0b10,
                ..AsmClobbers::default()
            }),
            "{identity:?}"
        );
        assert_eq!(clobbers(identity, "17"), Some(flags), "{identity:?}");
        // Both take `%` or `#` before a number or a name.
        assert_eq!(clobbers(identity, "#3"), Some(general(3)), "{identity:?}");
        assert_eq!(clobbers(identity, "#rax"), Some(general(0)), "{identity:?}");
    }
    // `argp`: GCC refuses it; Clang takes it, and the registers its code
    // never allocates, as clobbers that change nothing.
    assert_eq!(clobbers(Gcc, "16"), None);
    for name in [
        "16", "argp", "frame", "cr0", "dr7", "bnd3", "tmm7", "r16", "r31",
    ] {
        assert_eq!(
            clobbers(Clang, name),
            Some(AsmClobbers::default()),
            "{name}"
        );
    }
    assert_eq!(clobbers(Gcc, "cr0"), None);
    // GCC 14: `fpsr`, `frame`, `xmm0`, `mm0`, `r8`, `xmm8`, `xmm16`, `k1`,
    // then `r16`-`r31` and the end of the table.
    for (name, expected) in [
        ("18", Some(flags)),
        ("19", None),
        ("20", Some(sse(0))),
        (
            "28",
            Some(AsmClobbers {
                mmx: 1,
                ..AsmClobbers::default()
            }),
        ),
        ("36", Some(general(8))),
        ("44", Some(sse(8))),
        ("52", Some(sse(16))),
        (
            "69",
            Some(AsmClobbers {
                mask: 0b10,
                ..AsmClobbers::default()
            }),
        ),
        ("76", None),
        ("92", None),
        ("0x14", None),
    ] {
        assert_eq!(clobbers(Gcc, name), expected, "GCC {name}");
    }
    // Clang 23: `fpcr`, `fpsr`, `dirflag`, `frame`, `xmm0`, `mm0`, `r8`,
    // `xmm8`, `ymm1`, `xmm16`, `ymm17`, `zmm31`, `k7`, `cr0`, the end of
    // the table, and numbers in the radix their prefix gives.
    for (name, expected) in [
        ("18", Some(flags)),
        ("20", Some(flags)),
        ("21", Some(AsmClobbers::default())),
        ("22", Some(sse(0))),
        (
            "30",
            Some(AsmClobbers {
                mmx: 1,
                ..AsmClobbers::default()
            }),
        ),
        ("38", Some(general(8))),
        ("46", Some(sse(8))),
        ("55", Some(sse(1))),
        ("70", Some(sse(16))),
        ("87", Some(sse(17))),
        ("133", Some(sse(31))),
        (
            "141",
            Some(AsmClobbers {
                mask: 0x80,
                ..AsmClobbers::default()
            }),
        ),
        ("142", Some(AsmClobbers::default())),
        ("180", Some(AsmClobbers::default())),
        ("181", None),
        ("0x16", Some(sse(0))),
        ("026", Some(sse(0))),
        ("0b10110", Some(sse(0))),
        ("0x", None),
    ] {
        assert_eq!(clobbers(Clang, name), expected, "Clang {name}");
    }
}

/// WebAssembly has only the constraints every Clang target knows and names
/// no register, so an x86 letter is an invalid constraint and an x86
/// register clobber an unknown register there, as Clang 23 reports them
/// for `wasm32-wasip1`; the generic constraints and `memory` and `cc` stay.
#[test]
fn webassembly_takes_only_generic_constraints_and_clobbers() {
    let wasm = crate::configuration::CompilerConfiguration::default()
        .with_target(crate::target::Target::Wasm32Wasi)
        .with_gnu_extensions(true);
    let faults = |body: &str| {
        let source = format!("int f(int x, int *p) {{ int r = 0; {body} return r; }}");
        let mut faults = Vec::new();
        with_configuration(&source, wasm, |context, _| {
            faults.extend(
                context
                    .take_pending_errors()
                    .iter()
                    .filter_map(|e| match e {
                        | TranslationError::Semantic(e) => match e.kind {
                            | SemanticErrorKind::InvalidAsm(fault) => Some(fault),
                            | _ => None,
                        },
                        | _ => None,
                    }),
            );
        });
        faults
    };
    for (body, expected) in [
        ("__asm__(\"\" :: \"I\"(5));", AsmFault::InputConstraint),
        ("__asm__(\"\" : \"=a\"(r));", AsmFault::OutputConstraint),
        ("__asm__(\"\" : \"+q\"(r));", AsmFault::OutputConstraint),
        ("__asm__(\"\" ::: \"eax\");", AsmFault::UnknownRegister),
        ("__asm__(\"\" ::: \"xmm0\");", AsmFault::UnknownRegister),
    ] {
        assert_eq!(faults(body), [expected], "{body}");
    }
    for body in [
        "__asm__(\"\" : \"=r\"(r) : \"i\"(5), \"n\"(6), \"g\"(x), \"m\"(*p), \"0\"(x));",
        "__asm__ volatile(\"\" : \"=&r\"(r), \"=m\"(*p) : \"X\"(x) : \"memory\", \"cc\");",
        "__asm__(\"\" : [out] \"=r\"(r) : \"[out]\"(x));",
    ] {
        assert_eq!(faults(body), [], "{body}");
    }
}
