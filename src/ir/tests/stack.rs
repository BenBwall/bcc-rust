//! Text and verifier coverage of dynamic stack positions, GCC's builtin
//! non-local jumps and untyped calls, and aggregate fetches.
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

/// GCC's `__builtin_apply_args`, `__builtin_apply` and `__builtin_return`
/// as `apply_args`, `apply` and `apply_return`. LLVM has no intrinsic for
/// them: the argument block is filled from the parameters and the frame
/// address, the call goes through the assembly routine the module carries,
/// and the return is a `ret` of the function's own type from the result
/// block. GNU extension: GCC manual, "Constructing Calls".
#[test]
fn untyped_calls_round_trip_verify_and_reach_llvm() {
    let text = "function @callee(i64, f64) -> f64 external {
block0(v0: i64, v1: f64):
    return v1
}

function @f(i64, f64, i64, i64, i64, i64, i64, i64) -> f64 internal {
block0(v0: i64, v1: f64, v2: i64, v3: i64, v4: i64, v5: i64, v6: i64, v7: i64):
    v8 = apply_args
    v9 = func_addr @callee
    v10 = iconst.i64 8
    v11 = apply v9, v8, v10
    apply_return v11
    unreachable
}
";
    assert_round_trip(text);
    assert_eq!(verify_text(text), Vec::<String>::new());
    for bad in [
        text.replace("apply v9, v8, v10", "apply v10, v8, v10"),
        text.replace("apply v9, v8, v10", "apply v9, v0, v10"),
        text.replace("apply_return v11", "apply_return v10"),
    ] {
        assert!(verify_text(&bad).iter().any(|e| e.contains("ptr")), "{bad}");
    }
    let bad = text.replace("apply v9, v8, v10", "apply v9, v8, v8");
    assert!(verify_text(&bad).iter().any(|e| e.contains("i64")), "{bad}");
    let arena = Bump::new();
    let module = parse(&arena, text);
    let mut llvm = String::new();
    crate::backend::llvm::emit_module(&module, crate::target::Target::LinuxGnu, &mut llvm).unwrap();
    for expected in [
        // The routine, once, and its hidden declaration.
        "module asm\n",
        "    \"__bcc_builtin_apply:\"\n",
        // In a COMDAT group of its own, so a link of several objects
        // keeps one copy of the code.
        "    \"\\09.pushsection \
         .text.__bcc_builtin_apply,\\22axG\\22,@progbits,__bcc_builtin_apply,comdat\"\n",
        "    \"\\09.weak\\09__bcc_builtin_apply\"\n",
        "    \"\\09.hidden\\09__bcc_builtin_apply\"\n",
        "    \"\\09callq\\09*%r11\"\n",
        "declare hidden ptr @__bcc_builtin_apply(ptr, ptr, i64, ptr)",
        // The block: cleared, the register parameters at GCC's offsets
        // (%rdi at 40, %xmm0 at 48, %rsi at 32), the seventh general
        // parameter left on the stack but kept in use, and the address of
        // the stack arguments, 16 bytes above the frame address.
        "%v8 = alloca [192 x i8], align 16",
        "store [192 x i8] zeroinitializer, ptr %v8, align 16",
        "getelementptr inbounds i8, ptr %v8, i64 40\n  store i64 %v0,",
        "getelementptr inbounds i8, ptr %v8, i64 48\n  store double %v1,",
        "getelementptr inbounds i8, ptr %v8, i64 32\n  store i64 %v2,",
        "call void (...) @llvm.fake.use(i64 %v7)",
        "call ptr @llvm.frameaddress.p0(i32 0)",
        "call ptr @__bcc_builtin_apply(ptr @callee, ptr %v8, i64 8, ptr %",
        // `%xmm0` of the result block.
        "getelementptr inbounds i8, ptr %v11, i64 64",
        "ret double %",
        "@llvm.compiler.used = appending global [1 x ptr] [ptr @f]",
        "noinline",
        "\"disable-tail-calls\"=\"true\"",
    ] {
        assert!(llvm.contains(expected), "{expected}: {llvm}");
    }
    assert_eq!(
        llvm.matches("\"__bcc_builtin_apply:\"").count(),
        1,
        "{llvm}"
    );
    assert!(!llvm.contains("fake.use(i64 %v6)"), "{llvm}");
}

/// LLVM IR names only a function's own parameters and returns only a value
/// of its own type, so the LLVM back end refuses by name the two functions
/// whose blocks it could not make what GCC and the native back end make
/// them: an `apply_args` in a function defined without a prototype
/// (`unprototyped`, which a caller may pass anything), and an
/// `apply_return` in a function that returns nothing.
/// GNU extension: GCC manual, "Constructing Calls".
#[test]
fn llvm_refuses_the_untyped_calls_it_cannot_keep_faithful() {
    use crate::backend::llvm::EmitError;
    let unprototyped = "function @wrap() -> i64 internal unprototyped {
block0:
    v0 = apply_args
    v1 = iconst.i64 0
    return v1
}
";
    let void = "function @leave(ptr) internal {
block0(v0: ptr):
    apply_return v0
    unreachable
}
";
    for text in [unprototyped, void] {
        assert_round_trip(text);
        assert_eq!(verify_text(text), Vec::<String>::new());
    }
    let emit = |text: &str| {
        let arena = Bump::new();
        let module = parse(&arena, text);
        let mut llvm = String::new();
        crate::backend::llvm::emit_module(&module, crate::target::Target::LinuxGnu, &mut llvm)
            .map_err(|error| error.to_string())
    };
    assert_eq!(
        emit(unprototyped),
        Err(EmitError::ApplyArgsUnprototyped("wrap").to_string())
    );
    assert_eq!(
        emit(void),
        Err(EmitError::ApplyReturnVoid("leave").to_string())
    );
    assert!(emit(unprototyped).unwrap_err().starts_with(
        "not yet supported by the LLVM back end: __builtin_apply_args in a function without a \
         prototype (@wrap)"
    ));
    assert!(emit(void).unwrap_err().starts_with(
        "not yet supported by the LLVM back end: __builtin_return in a function returning void \
         (@leave)"
    ));
    // With a prototype, and with a result, both are emitted.
    assert_eq!(emit(&unprototyped.replace(" unprototyped", "")), Ok(()));
    let typed = void.replace("(ptr) internal", "(ptr) -> f64 internal");
    assert_eq!(emit(&typed), Ok(()));
}
