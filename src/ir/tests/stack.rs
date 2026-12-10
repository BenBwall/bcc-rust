//! Text and verifier coverage of dynamic stack positions, GCC's builtin
//! non-local jumps, and aggregate fetches.
use super::*;

#[test]
fn stack_positions_round_trip_and_verify() {
    let text = "function @f(i64) -> i32 external {
block0(v0: i64):
    v1 = stack_save
    v2 = dyn_alloca.i64 v0, align 16
    v3 = iconst.i32 7
    store.i32 v3, v2, align 4
    v4 = load.i32 v2, align 4
    stack_restore v1
    return v4
}
";
    assert_round_trip(text);
    assert_eq!(verify_text(text), Vec::<String>::new());
    let bad = text.replace("stack_restore v1", "stack_restore v0");
    assert!(verify_text(&bad).iter().any(|e| e.contains("ptr")));
    let arena = Bump::new();
    let module = parse(&arena, text);
    let mut llvm = String::new();
    crate::backend::llvm::emit_module(&module, crate::target::Target::WindowsGnu, &mut llvm)
        .unwrap();
    assert!(llvm.contains("llvm.stacksave.p0"), "{llvm}");
    assert!(llvm.contains("llvm.stackrestore.p0"), "{llvm}");
}

/// GCC's `__builtin_setjmp` and `__builtin_longjmp` as Clang emits them:
/// the frame address and stack position in words 0 and 2, then
/// `llvm.eh.sjlj.setjmp`; `llvm.eh.sjlj.longjmp` before `unreachable`.
#[test]
fn builtin_non_local_jumps_round_trip_verify_and_reach_llvm() {
    let text = "function @f(ptr) -> i32 external {
block0(v0: ptr):
    v1 = frame_address
    store.ptr v1, v0, align 8
    v2 = stack_save
    v3 = iconst.i64 16
    v4 = ptr_add inbounds v0, v3
    store.ptr v2, v4, align 8
    v5 = sjlj_setjmp v0
    return v5
}

function @g(ptr) external {
block0(v0: ptr):
    sjlj_longjmp v0
    unreachable
}
";
    assert_round_trip(text);
    assert_eq!(verify_text(text), Vec::<String>::new());
    for bad in [
        text.replace("sjlj_setjmp v0", "sjlj_setjmp v3"),
        text.replace(
            "function @g(ptr) external {\nblock0(v0: ptr):",
            "function @g(i64) external {\nblock0(v0: i64):",
        ),
    ] {
        assert!(verify_text(&bad).iter().any(|e| e.contains("ptr")), "{bad}");
    }
    let arena = Bump::new();
    let module = parse(&arena, text);
    let mut llvm = String::new();
    crate::backend::llvm::emit_module(&module, crate::target::Target::LinuxGnu, &mut llvm).unwrap();
    for expected in [
        "call ptr @llvm.frameaddress.p0(i32 0)",
        "call ptr @llvm.stacksave.p0()",
        "call i32 @llvm.eh.sjlj.setjmp(ptr %v0)",
        // The buffer reaches `llvm.eh.sjlj.longjmp` through an empty `asm`,
        // in a register, not addressed from the frame pointer it reloads.
        "%0 = call ptr asm \"\", \"=r,0\"(ptr %v0)\n  call void @llvm.eh.sjlj.longjmp(ptr %0)\n  \
         unreachable",
        "declare void @llvm.eh.sjlj.longjmp(ptr) #",
    ] {
        assert!(llvm.contains(expected), "{expected}: {llvm}");
    }
    assert!(!llvm.contains("read_register"), "{llvm}");
    // On Windows x64 the frame pointer `llvm.eh.sjlj.longjmp` reloads from
    // word 0 is `rbp`, which the prologue points into the frame, not the
    // frame address: word 0 takes `rbp` itself, after the frame address.
    for target in [
        crate::target::Target::WindowsGnu,
        crate::target::Target::WindowsMsvc,
    ] {
        let mut llvm = String::new();
        crate::backend::llvm::emit_module(&module, target, &mut llvm).unwrap();
        for expected in [
            "call i64 @llvm.read_register.i64(metadata !0)",
            "store ptr %v1, ptr %v0, align 8",
            "call i32 @llvm.eh.sjlj.setjmp(ptr %v0) #",
            "!0 = !{!\"rbp\"}",
            "\"frame-pointer\"=\"all\"",
            "returns_twice",
        ] {
            assert!(llvm.contains(expected), "{target:?} {expected}: {llvm}");
        }
        for opt in [
            crate::backend::llvm::OptLevel::O0,
            crate::backend::llvm::OptLevel::O2,
        ] {
            let assembly = crate::backend::llvm::emit_assembly(
                &module,
                target,
                crate::target::CodeOptions::default(),
                Some(opt),
            );
            let setjmp = assembly
                .split("#EH_SjLj_Setup")
                .next()
                .unwrap_or_else(|| panic!("{assembly}"));
            assert!(
                setjmp.contains("(%rsp), %rbp\n") && setjmp.contains("movq\t%rbp, "),
                "{target:?} {opt:?}: {assembly}"
            );
        }
    }
}

#[test]
fn aggregate_fetches_and_typed_variadic_tails_round_trip() {
    let text = "function @f(ptr, ptr, ptr) external {
block0(v0: ptr, v1: ptr, v2: ptr):
    v3 = va_arg_aggregate v0 : (ptr aggregate(size 4, align 4, [0: i32]))
    call_indirect v1(v2, v3) : (ptr, ..., ptr aggregate(size 4, align 4, [0: i32]))
    return
}
";
    assert_round_trip(text);
    assert_eq!(verify_text(text), Vec::<String>::new());
    let arena = Bump::new();
    let module = parse(&arena, text);
    assert!(
        verify(&module, Profile::PostAbi)
            .iter()
            .any(|e| e.contains("va_arg_aggregate"))
    );
    let malformed = text.replace("size 4", "size 1");
    assert_ne!(verify_text(&malformed), Vec::<String>::new());
}

#[test]
fn aggregate_fetch_descriptor_properties_are_verified_at_the_fetch() {
    let aggregate = "ptr aggregate(size 4, align 4, [0: i32])";
    for (property, descriptor) in [
        ("missing aggregate metadata", "(ptr)".to_owned()),
        ("extra parameter", format!("({aggregate}, i32)")),
        ("variadic descriptor", format!("({aggregate}, ...)")),
        ("returned value", format!("({aggregate}) -> i32")),
        (
            "wrong pointee",
            "(i32 aggregate(size 4, align 4, [0: i32]))".to_owned(),
        ),
    ] {
        let text = format!(
            "function @f(ptr) external {{\nblock0(v0: ptr):\n    v1 = va_arg_aggregate v0 : \
             {descriptor}\n    return\n}}\n"
        );
        let arena = Bump::new();
        let module = parse(&arena, &text);
        let (_, function) = module.functions().next().unwrap();
        let body = function.body.as_ref().unwrap();
        let fetch = body.block_insts(body.blocks().next().unwrap())[0];
        let scratch = Bump::new();
        let errors = verify_module(&module, Profile::PreAbi, &scratch);
        assert!(
            !errors.is_empty(),
            "{property} reached the interpreter: {text}"
        );
        assert!(
            errors
                .iter()
                .all(|error| error.item == "f" && error.location == Location::Inst(fetch)),
            "{property}: {errors:?}"
        );
        assert!(
            errors.iter().any(|error| matches!(
                error.kind,
                VerifierErrorKind::InstructionType {
                    opcode: Opcode::VaArgAggregate,
                    ..
                }
            )),
            "{property}: {errors:?}"
        );
    }
}

#[test]
fn dynamic_stack_alignment_survives_text_and_llvm_emission() {
    for alignment in [1, 16, 32, 64] {
        let text = format!(
            "function @f(i64) -> ptr external {{\nblock0(v0: i64):\n    v1 = dyn_alloca.i64 v0, \
             align {alignment}\n    return v1\n}}\n"
        );
        assert_round_trip(&text);
        assert_eq!(verify_text(&text), Vec::<String>::new());
        let arena = Bump::new();
        let module = parse(&arena, &text);
        let mut llvm = String::new();
        crate::backend::llvm::emit_module(&module, crate::target::Target::WindowsGnu, &mut llvm)
            .unwrap();
        assert!(
            llvm.lines()
                .any(|line| line.contains("alloca i8")
                    && line.contains(&format!("align {alignment}"))),
            "{llvm}"
        );
    }
    let legacy = "function @f(i64) -> ptr external {\nblock0(v0: i64):\n v1 = dyn_alloca.i64 v0\n \
                  return v1\n}\n";
    assert!(
        parse(&Bump::new(), legacy)
            .to_string()
            .contains("dyn_alloca.i64 v0, align 16")
    );
    for alignment in ["0", "3", "4294967296"] {
        let text = format!(
            "function @f(i64) -> ptr external {{\nblock0(v0: i64):\n v1 = dyn_alloca.i64 v0, \
             align {alignment}\n return v1\n}}\n"
        );
        let _error = parse_module(&Bump::new(), &text).unwrap_err();
    }
}

/// Where the locals live in memory, two slots never in use at once share an
/// offset only if no debugger could be shown both objects at once: variables
/// of sibling blocks, or of two inlined copies side by side. Variables of
/// one block, of nested blocks, or of an inlined copy and the function
/// around it do not, and a temporary shares only with temporaries.
/// C99: §6.2.1 paragraph 4, pp. 29-30; PDF pp. 41-42.
#[test]
fn slot_scopes_decide_which_slots_may_share() {
    let scope = |depth, open, close| SlotScope { depth, open, close };
    // `f` { `first` { `inner` } `second` }: scopes 0 to 3.
    let (function, first, inner, second) = (
        scope(0, 0, 4),
        scope(0, 1, 3),
        scope(0, 2, 3),
        scope(0, 3, 4),
    );
    let temporary = SlotScope::TEMPORARY;
    let allowed = |left: SlotScope, right: SlotScope| {
        assert_eq!(left.may_share(right), right.may_share(left));
        left.may_share(right)
    };
    assert!(allowed(first, second));
    assert!(allowed(inner, second));
    assert!(!allowed(first, first));
    assert!(!allowed(first, inner));
    for block in [function, first, inner, second] {
        assert!(!allowed(function, block));
        assert!(!allowed(temporary, block));
    }
    assert!(allowed(temporary, temporary));
    // Two copies of a body with scopes 0 and 1, inlined after those four.
    let (one, other) = (scope(0, 0, 2).inlined(4), scope(0, 1, 2).inlined(6));
    assert_eq!((one, other), (scope(1, 4, 6), scope(1, 7, 8)));
    assert!(allowed(one, other));
    assert!(!allowed(one, scope(0, 1, 2).inlined(4)));
    // The caller's block that holds the call is not recorded.
    assert!(!allowed(one, first));
    assert!(!allowed(one, second));
    assert!(!allowed(one, one.inlined(8)));
    assert_eq!(temporary.inlined(4), temporary);
}
