//! Calling-convention and assembler-name extensions at the lowering boundary.
use super::*;
use crate::backend::interpreter::{
    RuntimeValue,
    Termination,
    run_text,
};

#[test]
fn generated_globals_skip_all_user_symbol_names() {
    for source in [
        "char *p=\"X\"; int a __asm__(\".str\")=42; int main(void){return a;}",
        "int a __asm__(\".str\")=42; char *p=\"X\"; int main(void){return a;}",
        "char *p=\"X\"; int main(void){static int a __asm__(\".str\")=42; return a;}",
        "int main(void){{static int x=1;} static int a __asm__(\"main.x\")=42; return a;}",
        "int main(void){static int a __asm__(\"main.x\")=42; {static int x=1;} return a;}",
        "int main(void){char *p=\"X\"; static int a __asm__(\".str\")=42; return a;}",
        "extern int a __asm__(\".str\"); char *p=\"X\"; int a=42; int main(void){return a;}",
        "char *p=\"X\"; int a __asm__(\".str\")=42; int b __asm__(\".str.1\")=1; int \
         main(void){return a;}",
    ] {
        let text = lowered(source);
        assert_eq!(
            run_text(&text, "main").result.unwrap().termination,
            Termination::Returned(Some(RuntimeValue::Int(42))),
            "{source}\n{text}"
        );
    }
}

/// The header line of `@name` in the module text, or "" if it has none.
fn header<'t>(text: &'t str, name: &str) -> &'t str {
    let prefix = format!("function @{name}(");
    text.lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_default()
}

#[test]
fn overloaded_aliases_emit_both_bodies_and_windows_exports() {
    for target in [
        Target::LinuxGnu,
        Target::LinuxMusl,
        Target::WindowsGnu,
        Target::WindowsMsvc,
    ] {
        let windows = matches!(target, Target::WindowsGnu | Target::WindowsMsvc);
        for export in [false, true] {
            let annotation = if export && windows {
                "__declspec(dllexport)"
            } else {
                ""
            };
            let (integer, real) = if target == Target::WindowsMsvc {
                ("?f@@$$J0YAHH@Z", "?f@@$$J0YANN@Z")
            } else {
                ("_Z1fi", "_Z1fd")
            };
            let source = format!(
                "int ti(int n) {{return n+3;}} double td(double n) {{return n+5;}} {annotation} \
                 int f(int) __attribute__((overloadable,alias(\"ti\"))); {annotation} double \
                 f(double) __attribute__((overloadable,alias(\"td\"))); int main(void) {{return \
                 f(1)+(int)f(2.0);}}"
            );
            let text = lower_with(
                &source,
                crate::configuration::CompilerConfiguration::default()
                    .with_target(target)
                    .with_msvc_extensions(true),
            )
            .unwrap_or_else(|errors| panic!("{target:?} export={export}: {errors:?}\n{source}"));
            let arena = Bump::new();
            let module = parse_module(&arena, &text).unwrap();
            for (name, target_name) in [(integer, "ti"), (real, "td")] {
                let Some(crate::ir::Symbol::Function(id)) = module.symbol(name) else {
                    panic!("missing {name}: {text}");
                };
                let function = module.function(id);
                assert_eq!(
                    function.attributes.alias,
                    module.symbol(target_name),
                    "{text}"
                );
                assert_eq!(
                    function.attributes.dll,
                    if export && windows {
                        crate::ir::DllStorage::Export
                    } else {
                        crate::ir::DllStorage::Default
                    },
                    "{text}"
                );
            }
            assert_eq!(
                run_text(&text, "main").result.unwrap().termination,
                Termination::Returned(Some(RuntimeValue::Int(11))),
                "{text}"
            );
        }
    }
}

#[test]
fn aliases_to_overloads_use_emitted_symbols_and_keep_internal_bodies() {
    for target in [
        Target::LinuxGnu,
        Target::LinuxMusl,
        Target::WindowsGnu,
        Target::WindowsMsvc,
    ] {
        for internal in [false, true] {
            let name = match (target == Target::WindowsMsvc, internal) {
                | (true, true) => "?f@@YAHH@Z",
                | (true, false) => "?f@@$$J0YAHH@Z",
                | (false, true) => "_ZL1fi",
                | (false, false) => "_Z1fi",
            };
            let source = format!(
                "{} int f(int n) __attribute__((overloadable)) {{return n+4;}} int a(int) \
                 __attribute__((alias(\"{name}\"))); int main(void) {{return a(7);}}",
                if internal { "static" } else { "" }
            );
            let text = lower_for(&source, target).unwrap();
            let arena = Bump::new();
            let module = parse_module(&arena, &text).unwrap();
            let Some(crate::ir::Symbol::Function(alias)) = module.symbol("a") else {
                panic!("{text}");
            };
            assert_eq!(
                module.function(alias).attributes.alias,
                module.symbol(name),
                "{text}"
            );
            assert_eq!(
                run_text(&text, "main").result.unwrap().termination,
                Termination::Returned(Some(RuntimeValue::Int(11))),
                "{text}"
            );
        }
    }
}

#[test]
fn returns_twice_marks_declarations_from_the_retained_fact() {
    // MinGW's <setjmp.h> declares `_setjmp` and friends with the attribute;
    // glibc declares `_setjmp` without it, and the external catalog
    // supplies the same fact. C99 §7.13.2.1p4.
    let attributed = "int __attribute__((__nothrow__, __returns_twice__)) save(void *, void *);";
    let glibc = "typedef struct { long b[25]; } jmp_buf[1]; extern int _setjmp(jmp_buf); extern \
                 void longjmp(jmp_buf, int) __attribute__((__noreturn__));";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let source = format!("{attributed} int main(void) {{ return save(0, 0); }}");
        let text = lower_for(&source, target).unwrap_or_else(|e| panic!("{source}: {e:?}"));
        assert!(
            header(&text, "save").ends_with(" external returns_twice"),
            "{text}"
        );
        let source = format!(
            "{glibc} int main(void) {{ jmp_buf b; volatile int n = 0;\n if (_setjmp(b) == 0) {{ n \
             = 5; longjmp(b, 3); }}\n return n; }}"
        );
        let text = lower_for(&source, target).unwrap_or_else(|e| panic!("{source}: {e:?}"));
        assert!(
            header(&text, "_setjmp").ends_with(" external returns_twice"),
            "{text}"
        );
        assert!(header(&text, "longjmp").ends_with(" external"), "{text}");
        assert_eq!(
            run_text(&text, "main").result.unwrap().termination,
            Termination::Returned(Some(RuntimeValue::Int(5))),
            "{text}"
        );
    }
    // A local function of a cataloged spelling is another entity, but an
    // assembler label naming the symbol is the symbol.
    let source = "static int vfork(void) { return 1; } int main(void) { return vfork(); }";
    let text = lower_for(source, Target::LinuxGnu).unwrap();
    assert!(!text.contains("returns_twice"), "{text}");
    let source = "int save(void *) __asm__(\"_setjmp\"); int main(void) { return save(0); }";
    let text = lower_for(source, Target::LinuxGnu).unwrap();
    assert!(
        header(&text, "_setjmp").ends_with(" external returns_twice"),
        "{text}"
    );
}

/// The MSVC runtime's x64 `_setjmp` and `_setjmpex`, which its
/// `<setjmp.h>` declares with the buffer alone, also take the caller's
/// frame, as `cl` passes it and Clang passes `llvm.frameaddress(0)`; the
/// same declaration for MinGW-w64, whose header passes the frame itself,
/// keeps one parameter. C99 §7.13.1.1.
#[test]
fn msvc_setjmp_takes_the_callers_frame() {
    let source = "typedef struct { unsigned long long p[2]; } F; typedef F jmp_buf[16];\nint \
                  _setjmp(jmp_buf); int _setjmpex(jmp_buf);\nvoid longjmp(jmp_buf, int) \
                  __attribute__((noreturn));\njmp_buf b, c;\nint main(void) { volatile int n = \
                  1;\nif (_setjmp(b) == 0) { n = 5; longjmp(b, 3); }\nreturn n + _setjmpex(c); }";
    for (target, parameters) in [
        (Target::WindowsMsvc, "(ptr noundef, ptr noundef)"),
        (Target::WindowsGnu, "(ptr noundef)"),
    ] {
        let text = lower_for(source, target).unwrap_or_else(|e| panic!("{source}: {e:?}"));
        for name in ["_setjmp", "_setjmpex"] {
            assert_eq!(
                header(&text, name),
                format!("function @{name}{parameters} -> i32 external returns_twice"),
                "{text}"
            );
        }
        assert_eq!(
            text.matches("frame_address").count(),
            if target == Target::WindowsMsvc { 2 } else { 0 },
            "{text}"
        );
        assert_eq!(
            run_text(&text, "main").result.unwrap().termination,
            Termination::Returned(Some(RuntimeValue::Int(5))),
            "{text}"
        );
    }
}

/// A `_setjmp` that is not the Microsoft runtime's, because its parameter
/// is no pointer or it has internal linkage, takes no frame, as in Clang,
/// which adds it only for the library function called with a pointer.
/// A file without `<setjmp.h>` may declare such a function (the name is
/// reserved only at file scope, C99 §7.1.3p1); lowering once passed the
/// frame to its `int` parameter and produced invalid IR.
#[test]
fn msvc_setjmp_frame_is_only_for_the_runtimes() {
    for (declaration, call) in [
        ("static int _setjmp(int a) { return a + 4; }", "_setjmp(1)"),
        (
            "static int _setjmpex(int a) { return a + 4; }",
            "_setjmpex(1)",
        ),
        (
            "static int _setjmp(void *p) { return p != 0 ? 5 : 0; }",
            "_setjmp(&n)",
        ),
        ("int _setjmp(int a) { return a + 4; }", "_setjmp(1)"),
        ("int _setjmp(long a) { return (int)a + 4; }", "_setjmp(1)"),
    ] {
        let source = format!(
            "{declaration}\nint main(void) {{ volatile int n = 0; (void)n; return {call}; }}"
        );
        let text =
            lower_for(&source, Target::WindowsMsvc).unwrap_or_else(|e| panic!("{source}: {e:?}"));
        assert_eq!(text.matches("frame_address").count(), 0, "{text}");
        assert_eq!(
            run_text(&text, "main").result.unwrap().termination,
            Termination::Returned(Some(RuntimeValue::Int(5))),
            "{text}"
        );
    }
}

/// Clang's `__builtin_assume` lowers as `__assume` does, to the IR's
/// `assume` (LLVM's `llvm.assume`), leaving an operand with side effects
/// unevaluated; `__builtin_unpredictable` is its operand, Clang's
/// `!unpredictable` branch metadata having no place in the IR.
/// Clang extension: Clang Language Extensions, "`__builtin_assume`" and
/// "`__builtin_unpredictable`".
#[test]
fn clang_assumptions_lower_to_assume() {
    let source = "int f(int x) { __builtin_assume(x > 2); __builtin_assume(x++ > 0); if \
                  (__builtin_unpredictable(x > 3)) x += 1; return \
                  (int)__builtin_unpredictable(x); }\nint main(void) { return f(4) + f(3); }";
    let text = lower_for(source, Target::LinuxGnu).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    assert_eq!(text.matches(" assume.i1 ").count(), 1, "{text}");
    assert_eq!(
        run_text(&text, "main").result.unwrap().termination,
        Termination::Returned(Some(RuntimeValue::Int(8))),
        "{text}"
    );
}

#[test]
fn nondefault_calling_conventions_are_refused() {
    for (target, attribute) in [
        (Target::LinuxGnu, "ms_abi"),
        (Target::WindowsGnu, "sysv_abi"),
        (Target::WindowsMsvc, "sysv_abi"),
        (Target::LinuxGnu, "vectorcall"),
        (Target::WindowsGnu, "preserve_most"),
        (Target::LinuxGnu, "regcall"),
    ] {
        for source in [
            format!("__attribute__(({attribute})) int f(int x) {{ return x; }}"),
            format!("extern int f(int) __attribute__(({attribute}));"),
            format!(
                "extern int f(int) __attribute__(({attribute})); int main(void) {{return f(42);}}"
            ),
            format!(
                "typedef int (__attribute__(({attribute})) *F)(int); int main(void) {{ F p=0; \
                 return p(42); }}"
            ),
            format!(
                "int main(void) {{ return ((int (__attribute__(({attribute})) *)(int))0)(42); }}"
            ),
        ] {
            let errors = lower_for(&source, target).expect_err(&source);
            assert!(
                errors
                    .iter()
                    .any(|e| e.contains("not yet supported by lowering: calling conventions")),
                "{target:?}: {source}: {errors:?}"
            );
        }
    }
}

#[test]
fn default_or_ignored_calling_conventions_are_accepted() {
    for target in [
        Target::LinuxGnu,
        Target::LinuxMusl,
        Target::WindowsGnu,
        Target::WindowsMsvc,
    ] {
        let default = if matches!(target, Target::LinuxGnu | Target::LinuxMusl) {
            "sysv_abi"
        } else {
            "ms_abi"
        };
        for attribute in [
            default,
            "stdcall",
            "cdecl",
            "fastcall",
            "thiscall",
            "regparm(3)",
        ] {
            let source = format!(
                "__attribute__(({attribute})) int f(int x) {{return x;}} int main(void) {{return \
                 f(42);}}"
            );
            let text = lower_for(&source, target).unwrap();
            assert_eq!(
                run_text(&text, "main").result.unwrap().termination,
                Termination::Returned(Some(RuntimeValue::Int(42)))
            );
        }
    }
    // Attribute arguments with convention spellings do not change the ABI.
    drop(
        lower("int f(void) __attribute__((annotate(\"ms_abi\"))); int main(void){return 0;}")
            .unwrap(),
    );
}

#[test]
fn calling_convention_keywords_are_checked_in_types_and_declarations() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        let configuration = crate::configuration::CompilerConfiguration::default()
            .with_target(target)
            .with_msvc_extensions(true);
        for source in [
            "int __vectorcall f(int x){return x;}",
            "extern int __vectorcall f(int);",
            "typedef int (__vectorcall *F)(int); int main(void){F p=0; return p(42);}",
        ] {
            let errors = lower_with(source, configuration).expect_err(source);
            assert!(
                errors
                    .iter()
                    .any(|e| e.contains("not yet supported by lowering: calling conventions")),
                "{source}: {errors:?}"
            );
        }
        for keyword in ["__stdcall", "__cdecl", "__fastcall", "__thiscall"] {
            let source =
                format!("int {keyword} f(int x){{return x;}} int main(void){{return f(42);}}");
            assert!(lower_with(&source, configuration).is_ok(), "{source}");
        }
    }
}

#[test]
fn asm_labels_name_functions_and_objects() {
    for source in [
        "extern int f(void) __asm__(\"g\"); int g(void){return 42;} int main(void){return f();}",
        "int f(void) __asm__(\"g\"); int f(void){return 42;} int main(void){return f();}",
        "extern int a __asm__(\"b\"); int b=42; int main(void){return a;}",
        "extern int a[] __asm__(\"b\"); int *p=a; int b[1]={42}; int main(void){return p[0];}",
        "int a __asm__(\"b\")=42; int main(void){return a;}",
        "int main(void){static int a __asm__(\"b\")=42; return a;}",
        "int f(void); int f(void) __asm__(\"g\"); int f(void){return 42;} int (*p)(void)=f; int \
         main(void){return p();}",
    ] {
        for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
            let text = lower_for(source, target).unwrap();
            assert_eq!(
                run_text(&text, "main").result.unwrap().termination,
                Termination::Returned(Some(RuntimeValue::Int(42))),
                "{source}\n{text}"
            );
        }
    }
}

#[test]
fn nul_identifiers_cannot_reach_lowering() {
    for identifier in [r"f\u0000x", r"\u0000", r"f\U00000000x"] {
        drop(lower(&format!("int {identifier}(void) {{return 0;}}")).unwrap_err());
    }
}

#[test]
fn unsupported_asm_labels_are_refused() {
    for source in [
        "int f(void) __asm__(\"g\\0tail\"); int main(void){return f();}",
        "int f(void) __asm__(\"\"); int main(void){return f();}",
        "int f(void) __asm__(\"g\"); int f(void){return 1;} int g(void){return 2;}",
        "int b=1; int main(void){static int a __asm__(\"b\")=42; return a;}",
        "int a __asm__(\"b\")=1; int b=2; int main(void){return a;}",
        "int a __asm__(\"b\")=1; int b(void){return 42;}",
    ] {
        let errors = lower(source).expect_err(source);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("not yet supported by lowering: assembler labels")),
            "{source}: {errors:?}"
        );
    }
}

/// An automatic object's label names a register: a GNU local register
/// variable, an ordinary object outside `asm` operands. Without `register`
/// GCC and Clang ignore the label.
#[test]
fn automatic_asm_labels_are_local_register_variables() {
    for source in [
        "int main(void){int a __asm__(\"b\")=42; return a;}",
        "int main(void){register int a __asm__(\"rdi\")=42; return a;}",
    ] {
        let text = lowered(source);
        assert!(text.contains("iconst.i32 42"), "{source}: {text}");
    }
}

/// A local register variable in an SSE register places an `x` operand
/// there, under both identities: `{xmm1}` for a `double`.
/// GNU extension: GCC manual, "Local Register Variables".
#[test]
fn sse_register_variables_place_their_operands() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    for identity in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        let source = "double f(double v){register double d __asm__(\"xmm1\")=v; __asm__(\"addsd \
                      %%xmm1,%%xmm1\":\"+x\"(d)); return d;}";
        let text = lower_with(
            source,
            CompilerConfiguration::default().with_compiler_identity(identity),
        )
        .unwrap_or_else(|errors| panic!("{identity:?}: {errors:?}"));
        assert!(text.contains("out \"{xmm1}\" f64"), "{identity:?}: {text}");
    }
}

/// A local register variable whose register an operand cannot take, or
/// that is no general or SSE register, is refused rather than left in
/// another register: `%xmm16` and above for a scalar, x87 and MMX
/// registers, `%rsp` outside `r`, and under Clang's rules the high bytes
/// `ah`-`dh`.
#[test]
fn unplaceable_register_variable_operands_are_refused() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    for (identity, source) in [
        (
            CompilerIdentity::Clang,
            "double f(double v){register double d __asm__(\"xmm17\")=v; __asm__(\"\":\"+v\"(d)); \
             return d;}",
        ),
        (
            CompilerIdentity::Gcc,
            "double f(double v){register double d __asm__(\"xmm1\")=v; __asm__(\"\":\"+r\"(d)); \
             return d;}",
        ),
        (
            CompilerIdentity::Gcc,
            "long f(void){register long x __asm__(\"st\"); __asm__(\"\":\"=r\"(x)); return x;}",
        ),
        (
            CompilerIdentity::Gcc,
            "long f(void){register long x __asm__(\"mm0\"); __asm__(\"\":\"=r\"(x)); return x;}",
        ),
        (
            CompilerIdentity::Gcc,
            "unsigned long f(void){register unsigned long sp __asm__(\"rsp\"); \
             __asm__(\"\":\"=r\"(sp)); return sp;}",
        ),
        (
            CompilerIdentity::Clang,
            "int f(int v){register unsigned char c __asm__(\"bh\")=v; unsigned y; \
             __asm__(\"movzbl %b1, %0\":\"=r\"(y):\"q\"(c)); return y;}",
        ),
    ] {
        let errors = lower_with(
            source,
            CompilerConfiguration::default().with_compiler_identity(identity),
        )
        .expect_err(source);
        assert!(
            errors.iter().any(|error| error.contains(
                "not yet supported by lowering: an asm operand in this local register variable's \
                 register"
            )),
            "{identity:?} {source}: {errors:?}"
        );
    }
    // A general register inside the operand's class is placed there.
    let ir = lowered(
        "long f(long v){register long x __asm__(\"rdi\")=v; __asm__(\"\":\"+r\"(x)); return x;}",
    );
    assert!(ir.contains("{rdi}"), "{ir}");
}

/// GCC's `__builtin_setjmp` stores the frame address and the stack position
/// in words 0 and 2 before `sjlj_setjmp`, as Clang does, and
/// `__builtin_longjmp` ends its block; the interpreter runs the pair. GNU
/// extension: GCC manual, "Nonlocal Gotos".
#[test]
fn builtin_setjmp_saves_the_frame_and_stack_before_the_jump_point() {
    let source = "static void *b[5];\nstatic void jump(void) { __builtin_longjmp(b, 1); }\nint \
                  main(void) { volatile int n = 0;\n if (__builtin_setjmp(b) == 0) { n = 4; \
                  jump(); }\n return n + __builtin_setjmp(b); }";
    let text = lowered(source);
    pretty_assertions::assert_eq!(
        functions(&text),
        "\
global @b internal size 40, align 16 = zero

function @jump() internal {
block0:
    v0 = global_addr @b
    v1 = iconst.i32 1
    sjlj_longjmp v0
    unreachable
}

function @main() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = iconst.i32 0
    v1 = stack_addr slot0
    store.i32 volatile v0, v1, align 4
    v2 = global_addr @b
    v3 = frame_address
    store.ptr v3, v2, align 16
    v4 = stack_save
    v5 = iconst.i64 16
    v6 = ptr_add inbounds v2, v5
    store.ptr v4, v6, align 16
    v7 = sjlj_setjmp v2
    v8 = iconst.i32 0
    v9 = icmp.i32 eq v7, v8
    brif v9, block1, block2
block1:
    v10 = stack_addr slot0
    v11 = iconst.i32 4
    store.i32 volatile v11, v10, align 4
    call @jump()
    jump block2
block2:
    v12 = stack_addr slot0
    v13 = load.i32 volatile v12, align 4
    v14 = global_addr @b
    v15 = frame_address
    store.ptr v15, v14, align 16
    v16 = stack_save
    v17 = iconst.i64 16
    v18 = ptr_add inbounds v14, v17
    store.ptr v16, v18, align 16
    v19 = sjlj_setjmp v14
    v20 = iadd.i32 nsw v13, v19
    return v20
}
"
    );
    assert_eq!(
        run_text(&text, "main").result.unwrap().termination,
        Termination::Returned(Some(RuntimeValue::Int(4))),
        "{text}"
    );
}

/// GCC's outer frame and return addresses walk the frame-pointer chain:
/// one load per level from the frame address, and the return address in
/// the word above the frame reached, up to Clang's level 65535. Windows,
/// whose frames keep no chain, WebAssembly's outer return addresses and a
/// deeper level stay refused by name; WebAssembly's outer frame address is
/// null, as Clang makes it. The interpreter, whose frames link no machine
/// frames, stops with its own reason. GNU extension: GCC manual, "Return
/// Address".
#[test]
fn outer_frame_addresses_walk_the_frame_chain() {
    let source = "void *frame(void) { return __builtin_frame_address(2); }\nvoid *ret(void) { \
                  return __builtin_return_address(1); }";
    let text = lowered(source);
    pretty_assertions::assert_eq!(
        functions(&text),
        "\
function @frame() -> ptr external {
block0:
    v0 = iconst.i32 2
    v1 = frame_address
    v2 = load.ptr v1, align 8
    v3 = load.ptr v2, align 8
    return v3
}

function @ret() -> ptr external {
block0:
    v0 = iconst.i32 1
    v1 = frame_address
    v2 = load.ptr v1, align 8
    v3 = iconst.i64 8
    v4 = ptr_add inbounds v2, v3
    v5 = load.ptr v4, align 8
    return v5
}
"
    );
    for entry in ["frame", "ret"] {
        match run_text(&text, entry).result {
            | Err(crate::backend::interpreter::Trap::Unsupported(what, _)) => assert!(
                what.to_string()
                    .starts_with("a frame or return address of an outer frame"),
                "{what}"
            ),
            | other => panic!("{entry}: {other:?}"),
        }
    }
    // Clang's deepest level. Any outer level where no frame-pointer chain
    // links the frames is refused by name; a deeper level is Clang's error
    // under its identity and refused by name under GCC's
    // (`deep_frame_levels_walk_the_whole_chain` in the command-line tests).
    let deepest = "void *f(void) { return __builtin_frame_address(65535); }";
    let text = lower_for(deepest, Target::LinuxGnu).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(text.matches("load.ptr").count(), 65535);
    for (target, source, refusal) in [
        (Target::WindowsGnu, source, "above level 0 on this target"),
        (Target::WindowsMsvc, source, "above level 0 on this target"),
        (Target::Wasm32Wasi, source, "above level 0 on this target"),
    ] {
        let errors = lower_for(source, target).expect_err(source);
        assert!(
            errors.iter().any(|e| e.contains(refusal)),
            "{target:?}: {errors:?}"
        );
    }
    let frame_only = "void *frame(void) { return __builtin_frame_address(2); }";
    for target in [Target::Wasm32Unknown, Target::Wasm32Wasi] {
        let text = lower_for(frame_only, target).unwrap_or_else(|e| panic!("{target:?}: {e:?}"));
        assert!(text.contains("= null"), "{target:?}: {text}");
        assert!(!text.contains("load.ptr"), "{target:?}: {text}");
    }
}

/// A binary128 comparison builtin tests `uno` first and compares zeros
/// instead of a NaN, so libgcc's signaling `__lttf2` never sees one and no
/// "invalid" is raised for a quiet NaN (C99 §7.12.14p1), as GCC compares.
#[test]
fn binary128_comparison_builtins_stay_quiet() {
    let text = lowered("int f(__float128 a, __float128 b) { return __builtin_isless(a, b); }");
    assert!(
        text.contains("fcmp.f128 uno") && text.contains("select.f128"),
        "{text}"
    );
    let plain = lowered("int f(double a, double b) { return __builtin_isless(a, b); }");
    assert!(!plain.contains("uno"), "{plain}");
}

/// A GNU global register variable fixes its register in the module, used
/// or not, defines no global, and is read and written through the whole
/// register: a narrow variable is truncated and extended by its sign, and
/// a pointer converts. A read of `%rsp` reads the register, which is no
/// saved stack state.
/// GNU extension: GCC manual, "Global Register Variables".
#[test]
fn global_register_variables_are_fixed_registers() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let gcc = CompilerConfiguration::default().with_compiler_identity(CompilerIdentity::Gcc);
    let text = lower_with(
        "register long unused __asm__(\"r15\");
         register signed char c __asm__(\"rbx\");
         register int *p __asm__(\"r12\");
         register unsigned long sp __asm__(\"rsp\");
         int before(void) { return 1; }
         void set(signed char v, int *q) { c = v; p = q; }
         int get(void) { return c + *p; }
         unsigned long stack(void) { extern unsigned long sp; return sp; }",
        gcc,
    )
    .unwrap();
    assert!(text.contains("fixed registers rbx, r12, r15\n"), "{text}");
    assert!(!text.contains("global @"), "{text}");
    for line in [
        "v2 = sext.i64 v0\n    intrinsic x86.write_register 3, v2",
        "v3 = ptrtoint.i64 v1\n    intrinsic x86.write_register 12, v3",
        "v0 = intrinsic x86.read_register 3\n    v1 = trunc.i8 v0",
        "= intrinsic x86.read_register 12\n",
        "inttoptr.ptr",
        "v0 = intrinsic x86.read_register 4\n",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
}

/// Lowering refuses, at the declaration and used or not, a register a
/// call may change, the frame pointer, a register outside the general
/// ones, a type that is no integer or pointer of at most 64 bits, an
/// assignment to the stack pointer, and every such variable on
/// WebAssembly.
#[test]
fn unsupported_global_register_variables_are_refused() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let gcc = CompilerConfiguration::default().with_compiler_identity(CompilerIdentity::Gcc);
    for (configuration, source) in [
        (gcc, "register long x __asm__(\"rax\");"),
        (gcc, "register long x __asm__(\"rdi\");"),
        (gcc, "register long x __asm__(\"r10\");"),
        (gcc, "register long x __asm__(\"rbp\");"),
        (gcc, "register long x __asm__(\"xmm15\");"),
        (gcc, "register double x __asm__(\"r15\");"),
        (gcc, "register __int128 x __asm__(\"r12\");"),
        (gcc, "register struct { long a; } x __asm__(\"r15\");"),
        (gcc, "register int x __asm__(\"rsp\");"),
        (
            gcc.with_target(Target::Wasm32Wasi),
            "register long x __asm__(\"r15\");",
        ),
        (
            CompilerConfiguration::default(),
            "register long x __asm__(\"rbp\");",
        ),
    ] {
        let errors = lower_with(source, configuration).expect_err(source);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("a global register variable other than")),
            "{source}: {errors:?}"
        );
    }
    let errors = lower_with(
        "register long sp __asm__(\"rsp\"); void f(long v) { sp = v; }",
        gcc,
    )
    .expect_err("an assignment to the stack pointer");
    assert!(
        errors.iter().any(
            |error| error.contains("an assignment to a register variable in the stack pointer")
        ),
        "{errors:?}"
    );
}

/// A non-local goto, which `longjmp` performs, carries the fixed registers
/// to the label: the jump saves them after the receiver's `jmp_buf` and
/// the dispatch restores them (GCC PR rtl-optimization/51447).
#[test]
fn a_nonlocal_goto_carries_the_global_registers() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let text = lower_with(
        "register long x __asm__(\"r12\");
         long f(void) {
             __label__ out;
             void g(long v) { x = v; goto out; }
             g(3);
             return 0;
         out:
             return x;
         }",
        CompilerConfiguration::default().with_compiler_identity(CompilerIdentity::Gcc),
    )
    .unwrap();
    // The receiver has a word for the register after its 216 bytes.
    assert!(text.contains("stack_slot 224, align 16"), "{text}");
    let jump = text
        .split("function @g")
        .nth(1)
        .expect("the nested function");
    let saved = jump.find("x86.read_register 12").expect("the jump saves");
    assert!(saved < jump.find("call @longjmp").unwrap(), "{text}");
    let resumed = text.split("function @g").next().unwrap();
    assert!(
        resumed.contains("iconst.i64 216") && resumed.matches("x86.write_register 12").count() == 1,
        "{text}"
    );
}

/// A global register variable that is an `asm` operand is its register,
/// as an input, an output and both, so the operand's constraint names the
/// register alone; a constraint that excludes the register takes a copy.
/// A fixed register a constraint names for another value is borrowed:
/// read before the statement and written back after it, also with goto
/// labels, as GCC 13.3 keeps the variable's value.
/// GNU extension: GCC manual, "Global Register Variables".
#[test]
fn asm_operands_respect_the_global_registers() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let gcc = CompilerConfiguration::default().with_compiler_identity(CompilerIdentity::Gcc);
    let function = |body: &str| {
        let source = format!(
            "register long x __asm__(\"rbx\");
             register long y __asm__(\"r12\");
             long f(long in) {{ long out = 0; {body} return out; }}"
        );
        lower_with(&source, gcc).unwrap()
    };
    // The variable is `%rbx` (`{rbx}` in LLVM's spelling of the IR's
    // constraint), read for the input and assigned from the output.
    let bound = function("__asm__(\"incq %0\" : \"+r\"(x));");
    assert!(
        bound.contains("out \"{rbx}\" i64") && !bound.contains("out \"r\""),
        "{bound}"
    );
    assert_eq!(bound.matches("x86.read_register 3").count(), 1, "{bound}");
    assert_eq!(bound.matches("x86.write_register 3").count(), 1, "{bound}");
    let input = function("__asm__(\"mov %1, %0\" : \"=r\"(out) : \"r\"(y));");
    assert!(input.contains("in \"{r12}\" i64"), "{input}");
    assert!(!input.contains("x86.write_register"), "{input}");
    // `%rax` cannot be the variable in `%rbx`: a copy, in and out.
    let copied = function("__asm__(\"incq %0\" : \"+a\"(x));");
    assert!(
        copied.contains("out \"{rax}\" i64") && !copied.contains("{rbx}"),
        "{copied}"
    );
    // An input tied to the output needs its register, which another
    // input holds as the variable: the output takes a free register.
    let displaced = function("__asm__(\"addq %1, %0\" : \"=r\"(y) : \"r\"(y), \"0\"(in));");
    assert!(
        displaced.contains("(out \"r\" i64") && displaced.contains("in \"{r12}\" i64"),
        "{displaced}"
    );
    // `b` for another value borrows `%rbx`.
    for body in [
        "__asm__ volatile(\"mov $11, %0\" : \"=b\"(out));",
        "__asm__ volatile(\"nop\" : : \"b\"(in));",
        "__asm__ goto(\"jmp %l1\" : : \"b\"(in) : : done); done:;",
        "__asm__ volatile(\"nop\" : : \"b\"(y));",
    ] {
        let text = function(body);
        let saved = text.find("x86.read_register 3").expect(body);
        let statement = text.find("asm ").expect(body);
        let restored = text.find("x86.write_register 3").expect(body);
        assert!(saved < statement && statement < restored, "{body}\n{text}");
    }
    // A clobber is the template's own assignment: nothing is restored.
    let clobbered = function("__asm__ volatile(\"mov $11, %%rbx\" : : : \"rbx\");");
    assert!(!clobbered.contains("x86.write_register"), "{clobbered}");
    // Inputs that are the variable twice are one read of the register.
    let twice = function("__asm__(\"leaq (%1,%2), %0\" : \"=r\"(out) : \"r\"(y), \"r\"(y));");
    assert_eq!(twice.matches("in \"{r12}\" i64").count(), 2, "{twice}");
    let operands = twice.split("asm ").nth(1).expect("the statement");
    let line = operands.lines().next().expect("the statement");
    let values: Vec<&str> = line
        .split("in \"{r12}\" i64 ")
        .skip(1)
        .map(|rest| rest.split([',', ')']).next().unwrap_or_default())
        .collect();
    assert_eq!(values[0], values[1], "{twice}");
    // The declaration that names the register may follow the statement:
    // the completed facts bind the operand.
    let late = lower_with(
        "extern long y;
         void f(void) { __asm__(\"incq %0\" : \"+r\"(y)); }
         register long y __asm__(\"r12\");",
        gcc,
    )
    .unwrap();
    assert!(
        late.contains("out \"{r12}\" i64") && !late.contains("out \"r\""),
        "{late}"
    );
}

/// A local register variable in a register a global register variable
/// fixes is refused at its declaration, used or not and of any type: GCC
/// keeps both in the register, which lowering does not implement. One in
/// a register no global variable fixes stays a local value.
/// GNU extension: GCC manual, "Local Register Variables".
#[test]
fn a_local_in_a_global_register_variable_s_register_is_refused() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let gcc = CompilerConfiguration::default().with_compiler_identity(CompilerIdentity::Gcc);
    for body in [
        "register long t __asm__(\"r12\") = in; return t;",
        "register unsigned char t __asm__(\"r12\") = 0; __asm__(\"incb %0\" : \"+r\"(t)); return \
         t;",
        "register double t __asm__(\"r12\") = 1; return (long)t;",
        "register long t __asm__(\"r12\"); return in;",
        "register long t __asm__(\"r12\") = in; long g(void) { return t; } return g();",
    ] {
        let source = format!("register long y __asm__(\"r12\"); long f(long in) {{ {body} }}");
        let errors = lower_with(&source, gcc).expect_err(body);
        assert!(
            errors.iter().any(|error| error.contains(
                "a local register variable in the register of a global register variable"
            )),
            "{body}: {errors:?}"
        );
    }
    let other = lower_with(
        "register long y __asm__(\"r12\");
         long f(long in) { register long t __asm__(\"r13\") = in; __asm__(\"incq %0\" : \
         \"+r\"(t)); return t; }",
        gcc,
    )
    .unwrap();
    assert!(other.contains("out \"{r13}\" i64"), "{other}");
    assert!(!other.contains("x86.write_register 13"), "{other}");
}

/// An address of a global register variable taken before the declaration
/// that names its register, which semantic analysis cannot reject yet, is
/// refused by name (GCC 13.3 reports an internal error): no global and no
/// relocation stands in for the register.
#[test]
fn an_early_address_of_a_global_register_variable_is_refused() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let gcc = CompilerConfiguration::default().with_compiler_identity(CompilerIdentity::Gcc);
    for source in [
        "extern long x; long *p = &x; register long x __asm__(\"r12\");",
        "extern long x; long *f(void) { return &x; } register long x __asm__(\"r12\");",
        // A memory operand takes the address.
        "extern long x; void f(void) { __asm__(\"incq %0\" : \"+m\"(x)); } register long x \
         __asm__(\"r12\");",
    ] {
        let errors = lower_with(source, gcc).expect_err(source);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("the address of a global register variable")),
            "{source}: {errors:?}"
        );
    }
}

/// GCC's untyped calls lower to `apply_args`, `apply` with the byte count
/// as an `i64`, and `apply_return`, after which nothing runs; a target
/// without System V's registers refuses them by name. GNU extension: GCC
/// manual, "Constructing Calls".
/// <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>
#[test]
fn untyped_calls_lower_to_the_apply_operations() {
    let gcc = |target| {
        crate::configuration::CompilerConfiguration::default()
            .with_gnu_extensions(true)
            .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc)
            .with_target(target)
    };
    let source = "long target(long a, double b);\nlong forward(long a, double b) {\n  \
                  __builtin_return(__builtin_apply((void (*)())target, __builtin_apply_args(), \
                  16));\n}\n";
    let text = lower_with(source, gcc(Target::LinuxGnu)).unwrap_or_else(|e| panic!("{e:?}"));
    pretty_assertions::assert_eq!(
        functions(&text),
        "\
function @forward(i64 noundef, f64 noundef) -> i64 external {
block0(v0: i64, v1: f64):
    v2 = func_addr @target
    v3 = apply_args
    v4 = iconst.i32 16
    v5 = iconst.i64 16
    v6 = apply v2, v3, v5
    apply_return v6
    unreachable
}

function @target(i64 noundef, f64 noundef) -> i64 external
"
    );
    // A definition without a prototype may be passed anything, which only
    // the machine's registers show: the function says so for the LLVM back
    // end (C99 §6.5.2.2p6). One with a prototype, or without the block,
    // does not.
    for (definition, unprototyped) in [
        ("long wrap() { return (long)__builtin_apply_args(); }", true),
        (
            "long wrap(a, b) long a, b; { return (long)__builtin_apply_args(); }",
            true,
        ),
        (
            "long wrap(void) { return (long)__builtin_apply_args(); }",
            false,
        ),
        ("long wrap() { return 0; }", false),
        ("long wrap(void *p) { __builtin_return(p); }", false),
    ] {
        let text =
            lower_with(definition, gcc(Target::LinuxGnu)).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(
            text.contains(" external unprototyped {"),
            unprototyped,
            "{definition}: {text}"
        );
    }
    // GCC: "function 'g' can never be inlined because it uses
    // '__builtin_return' or '__builtin_apply_args'", for an emitted
    // `always_inline` function; `__builtin_apply` alone is no reason.
    let always = "__attribute__((always_inline)) inline";
    for (body, refused) in [
        ("return __builtin_apply_args();", true),
        ("__builtin_return(p);", true),
        ("return __builtin_apply(0, p, 0);", false),
    ] {
        let source = format!("{always} void *g(void *p) {{ {body} }}\nvoid *(*use)(void *) = g;");
        let result = lower_with(&source, gcc(Target::LinuxGnu));
        if refused {
            let errors = result.expect_err(&source);
            assert!(
                errors.iter().any(|e| e.contains(
                    "an always_inline function uses '__builtin_return' or '__builtin_apply_args'"
                )),
                "{body}: {errors:?}"
            );
        } else {
            let text = result.unwrap_or_else(|errors| panic!("{body}: {errors:?}"));
            assert!(text.contains("apply v"), "{text}");
        }
    }
    // A function nothing emits is not refused, as GCC drops it unread.
    let unused = format!("static {always} void *g(void *p) {{ __builtin_return(p); }}");
    let text = lower_with(&unused, gcc(Target::LinuxGnu)).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!text.contains("apply_return"), "{text}");
    for target in [Target::WindowsGnu, Target::WindowsMsvc, Target::Wasm32Wasi] {
        for call in [
            "__builtin_apply_args()",
            "__builtin_apply(0, p, 0)",
            "__builtin_return(p)",
        ] {
            let source = format!("void f(void *p) {{ {call}; }}");
            let errors = lower_with(&source, gcc(target)).expect_err(&source);
            assert!(
                errors.iter().any(|e| e.contains(
                    "__builtin_apply_args, __builtin_apply and __builtin_return on this target"
                )),
                "{target:?} {call}: {errors:?}"
            );
        }
    }
}

/// `__builtin_fabs`, `__builtin_fabsf` and `__builtin_fabsl` of a constant
/// fold after converting the argument to the parameter type as an
/// assignment would: narrowed from a wider format (an x87 or binary128
/// `long double`, `__float128`), from an integer or `_Float16`, the real
/// part of a complex value, and under GCC's rules a decimal one. The bytes
/// are what GCC 13 and 14 and Clang 18 and 23 store, on x86-64 and wasm32.
/// C99: §7.12.7.2, p. 228; PDF p. 240.
#[test]
fn floating_absolute_values_fold_converted_arguments() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity as I,
    };
    const X86: Target = Target::LinuxGnu;
    const WASM: Target = Target::Wasm32Unknown;
    for (target, identity, declaration, bytes) in [
        (X86, I::Gcc, "float r = __builtin_fabsf(-1.1L);", "cdcc8c3f"),
        (
            X86,
            I::Gcc,
            "double r = __builtin_fabs(-1.1Q);",
            "9a9999999999f13f",
        ),
        (X86, I::Gcc, "float r = __builtin_fabsf(-1.1Q);", "cdcc8c3f"),
        (
            X86,
            I::Gcc,
            "long double r = __builtin_fabsl(-1.1Q);",
            "cdcccccccccccc8cff3f000000000000",
        ),
        (
            X86,
            I::Clang,
            "double r = __builtin_fabs(-9007199254740993LL);",
            "0000000000004043",
        ),
        (
            X86,
            I::Clang,
            "float r = __builtin_fabsf((_Float16)-1.099609375);",
            "00c08c3f",
        ),
        (
            X86,
            I::Gcc,
            "double r = __builtin_fabs(-1.25DD);",
            "000000000000f43f",
        ),
        (
            X86,
            I::Clang,
            "long double r = __builtin_fabsl(-2.5 + 1.0i);",
            "00000000000000a00040000000000000",
        ),
        (
            X86,
            I::Clang,
            "float r = __builtin_fabsf(-1e300);",
            "0000807f",
        ),
        (
            WASM,
            I::Clang,
            "double r = __builtin_fabs(-1.1L);",
            "9a9999999999f13f",
        ),
        (
            WASM,
            I::Gcc,
            "float r = __builtin_fabsf(-1.1L);",
            "cdcc8c3f",
        ),
        (
            WASM,
            I::Clang,
            "long double r = __builtin_fabsl(-9007199254740993LL);",
            "00000000000000080000000000003440",
        ),
        (
            WASM,
            I::Gcc,
            "long double r = __builtin_fabsl(-1e300);",
            "00000000000000c0590780c8437ee343",
        ),
        (
            WASM,
            I::Clang,
            "long double r = __builtin_fabsl(-2.5 + 1.0i);",
            "00000000000000000000000000400040",
        ),
    ] {
        let configuration = CompilerConfiguration::default()
            .with_compiler_identity(identity)
            .with_target(target);
        let text = lower_with(declaration, configuration)
            .unwrap_or_else(|errors| panic!("{target:?} {identity:?} {declaration}: {errors:?}"));
        assert!(
            text.contains(&format!("= bytes \"{bytes}\"")),
            "{target:?} {identity:?} {declaration}: {text}"
        );
    }
}

/// A nested function is emitted with the body around it, called or not, as
/// in GCC; what it references must be reached with that body. A static
/// function only an uncalled nested function names was omitted, and
/// lowering the nested body stopped with an internal error (GCC's
/// `debug/debug-4.c`). GNU extension: GCC manual, "Nested Functions".
#[test]
fn uncalled_nested_functions_reach_what_they_name() {
    let gcc = crate::configuration::CompilerConfiguration::default()
        .with_gnu_extensions(true)
        .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc);
    let ir = lower_with(
        "static int bar(int x) { return x; }
void foo(void) { int e = 1; { int baz(void) { return bar(e); } } }",
        gcc,
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"));
    assert!(ir.contains("function @bar("), "{ir}");
    assert!(ir.contains("function @baz."), "{ir}");
}
