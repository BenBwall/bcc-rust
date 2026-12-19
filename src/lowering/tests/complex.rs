//! Complex scalar value semantics and ABI transport on all supported targets.
use super::*;
use crate::{
    abi::lower_abi,
    backend::interpreter::{
        DefaultHost,
        Outcome,
        RuntimeValue,
        Termination,
        Trap,
        UbKind,
        run,
    },
    ir::Value,
    optimizer::{
        OptimizerOptions,
        optimize,
    },
};

const PROGRAM: &str = r"
static double _Complex original = __builtin_complex(3., -4.);
static double _Complex array[2] = {2. + 3.i, -5. + 7.i};
static _Bool imaginary_truth = 1.i;
static struct { _Bool truth; } bool_record = { 2.i };
static double _Complex negative_imaginary_zero=__builtin_complex(2.,-0.)+1.;
float crealf(float _Complex); float cimagf(float _Complex);
static float _Complex narrow_step(float _Complex x) {
 return x*__builtin_complex(2.f,0.f)/__builtin_complex(2.f,0.f);
}
static int real_calls, imag_calls;
static double real(void) { ++real_calls; return -0.; }
static double imaginary(void) { ++imag_calls; return 5.; }
static double _Complex change(double _Complex *p) { *p = 99. + 100.i; return 1. + 2.i; }
static double _Complex transform(double _Complex x) { return x * (2. - 1.i) + (1. + 3.i); }
static double _Complex exhausted(double a,double b,double c,double d,double e,double f,double g,double h,...) {
 __builtin_va_list ap; __builtin_va_start(ap,h);
 double _Complex x = __builtin_va_arg(ap,double _Complex);
 double _Complex y = __builtin_va_arg(ap,double _Complex);
 int tail = __builtin_va_arg(ap,int); __builtin_va_end(ap);
 return x+y+(a+b+c+d+e+f+g+h+tail);
}
struct __attribute__((packed)) Packed { char c; volatile double _Complex z; };
struct Wrapped { double _Complex z; int count; };
static struct Wrapped wrap(struct Wrapped x) { x.z *= 1.i; ++x.count; return x; }
int main(void) {
 double _Complex z = __builtin_complex(real(),imaginary());
 if(real_calls!=1 || imag_calls!=1 || !__builtin_signbit(__real__ z)) return 1;
 double *ip = &__imag__ z; *ip=-2.; __real__ z=4.;
 z += original; z -= 1.+2.i; z *= 1.i; z /= 2.;
 if(z != 4.+3.i || !z || !(_Bool)(1.i) || (_Bool)__builtin_complex(0.,-0.)) return 2;
 unsigned long long large=0xffffffffffffffffULL;
 double _Complex converted=large;
 if(__real__ converted!=(double)large || __imag__ converted!=0. || (int)(7.5+100.i)!=7) return 3;
 float _Complex narrow=__builtin_complex(1.25f,-2.5f); double _Complex wide=narrow;
 if(wide!=1.25-2.5i) return 4;
 double _Complex (*fp)(double _Complex)=transform;
 if(fp(array[0])!=8.+7.i) return 5;
 if(exhausted(1,2,3,4,5,6,7,8,2.+3.i,4.+5.i,9)!=51.+8.i) return 6;
 volatile double big=0x1.fffffffffffffp+1021, tiny=0x1p-1020;
 double _Complex value=__builtin_complex(big,big), ratio=value/value;
 if(ratio!=1.) return 7;
 value=__builtin_complex(tiny,tiny); ratio=value/value;
 if(ratio!=1.) return 8;
 int selected=0; z=selected?__builtin_complex(real(),imaginary()):original;
 if(z!=original || real_calls!=1 || imag_calls!=1) return 9;
 struct Packed packed={1,9.-10.i}; double _Complex snapshot=packed.z;
 packed.z=11.+12.i; if(snapshot!=9.-10.i) return 10;
 z=3.+4.i; value=z+change(&z); if(value!=4.+6.i) return 11;
 volatile double zero=0.; z=__builtin_complex(2.,-zero);
 if(!__builtin_signbit(__imag__(z+1.)) || !__builtin_signbit(__imag__(1.+z))) return 12;
 if((z && 1.i)!=1 || (zero || z)!=1) return 13;
 z=selected?1.:original; if(z!=original) return 14;
 z=({ double _Complex t=2.+3.i; t; }); if(z!=2.+3.i) return 15;
 static _Bool local_truth=3.i;
 if(!imaginary_truth || !bool_record.truth || !local_truth) return 16;
 if(__imag__ real()!=0. || real_calls!=2) return 17;
 float (*extract)(float _Complex)=crealf;
 if(narrow_step(narrow)!=narrow || extract(narrow)!=1.25f || cimagf(narrow)!=-2.5f) return 18;
 if(!__builtin_signbit(__imag__ negative_imaginary_zero)) return 19;
 struct Wrapped wrapped={3.+4.i,5}; wrapped=wrap(wrapped);
 if(wrapped.z!=-4.+3.i || wrapped.count!=6) return 20;
 double _Complex *literal=&(double _Complex){1.+2.i};
 if(*literal!=1.+2.i) return 21;
 struct Wrapped cleared={0}; if(cleared.z || cleared.count) return 22;
 return 0;
}
";

#[test]
fn complex_values_execute_before_and_after_abi_and_optimization() {
    for target in [
        Target::LinuxGnu,
        Target::LinuxMusl,
        Target::WindowsGnu,
        Target::WindowsMsvc,
    ] {
        let text =
            lower_for(PROGRAM, target).unwrap_or_else(|errors| panic!("{target:?}: {errors:?}"));
        for stage in 0..3 {
            let arena = Bump::new();
            let scratch = Bump::new();
            let mut module = parse_module(&arena, &text).unwrap();
            if stage == 2 {
                let mut options = OptimizerOptions::default();
                options.verify_each = true;
                _ = optimize(&mut module, &options, &scratch);
            }
            if stage > 0 {
                lower_abi(&mut module, target, &scratch).unwrap();
            }
            let errors = verify_module(&module, module.profile(), &scratch);
            assert!(errors.is_empty(), "{errors:?}");
            let mut host = DefaultHost::for_target(&scratch, target);
            let outcome = run(&module, "main", &[], &mut host);
            assert!(
                matches!(
                    outcome,
                    Ok(Outcome {
                        termination: Termination::Returned(Some(RuntimeValue::Int(0))),
                        ..
                    })
                ),
                "{target:?} stage {stage}: {outcome:?}\n{module}"
            );
        }
    }
}

#[test]
fn complex_x87_retains_scalar_result_identity() {
    let text = lower_for(
        "long double _Complex f(long double _Complex x){return x;} struct S {long double a,b;}; \
         struct S g(struct S x){return x;}",
        Target::LinuxGnu,
    )
    .unwrap();
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse_module(&arena, &text).unwrap();
    lower_abi(&mut module, Target::LinuxGnu, &scratch).unwrap();
    let text = module.to_string();
    assert!(
        text.contains("@f(ptr registers(f80, f80, offset 16, complex, align 16)"),
        "{text}"
    );
    assert!(text.contains("@g(ptr sret(size 32, align 16)"), "{text}");
    let parsed = parse_module(&arena, &text).unwrap();
    assert_eq!(parsed.to_string(), text);
    assert!(verify_module(&parsed, Profile::PostAbi, &scratch).is_empty());
}

#[test]
fn complex_constant_division_avoids_intermediate_overflow() {
    let source = "static double _Complex z=(0x1p1020+0x1p1020i)/(0x1p1020+0x1p1020i); int \
                  main(void){return z!=1.;}";
    assert_eq!(
        numeric_programs::run_main("folded complex division", source, Target::LinuxGnu),
        0
    );
}

#[test]
fn complex_abi_uses_nominal_alignment() {
    let text = lower_for(
        "typedef _Complex long double Low __attribute__((aligned(8))); Low f(Low x){return x;}",
        Target::LinuxGnu,
    )
    .unwrap();
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse_module(&arena, &text).unwrap();
    lower_abi(&mut module, Target::LinuxGnu, &scratch).unwrap();
    assert!(verify_module(&module, Profile::PostAbi, &scratch).is_empty());
    assert!(
        module
            .to_string()
            .contains("registers(f80, f80, offset 16, complex, align 16)")
    );
    assert!(module.to_string().contains("byval(size 32, align 16"));
}

#[test]
fn complex_call_copies_keep_nominal_alignment() {
    for (real, slot) in [
        ("float", "stack_slot 8, align 4"),
        ("double", "stack_slot 16, align 8"),
    ] {
        let source = format!(
            "typedef {real} _Complex Low __attribute__((aligned(1))); extern void sink(Low); void \
             forward(Low x){{sink(x);}}"
        );
        let text = lower_for(&source, Target::LinuxGnu).unwrap();
        // There is no return area or local object here: the outgoing scalar
        // copy itself must have a slot with the nominal alignment.
        assert!(text.contains(slot), "{text}");
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse_module(&arena, &text).unwrap();
        lower_abi(&mut module, Target::LinuxGnu, &scratch).unwrap();
        assert!(verify_module(&module, Profile::PostAbi, &scratch).is_empty());
    }
}

#[test]
fn complex_payloads_preserve_common_record_sizes() {
    assert_eq!(size_of::<ssa::Op<'_>>(), 32);
    assert_eq!(size_of::<(ssa::Op<'_>, Option<Value>)>(), 48);
    assert_eq!(size_of::<InstData>(), 16);
}

#[test]
fn imaginary_real_operand_preserves_call_and_volatile_load() {
    let text = lower(
        "extern double external(void); double f(void){return __imag__ external();} double \
         g(volatile double *p){return __imag__ *p;}",
    )
    .unwrap();
    assert!(text.contains("call @external("), "{text}");
    assert!(text.contains("load.f64 volatile"), "{text}");
    let text = lower(
        "extern int external_int(void); double f(void){return (double)__imag__ external_int();} \
         double g(volatile int *p){return 1.0+__imag__ *p;} double h(void){return __imag__ \
         external_int()?1.:2.;}",
    )
    .unwrap();
    assert_eq!(text.matches("call @external_int(").count(), 2, "{text}");
    assert!(text.contains("load.i32 volatile"), "{text}");
}

#[test]
fn complex_arguments_preserve_meaningful_poison_in_registers_and_memory() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        for real in ["float", "double"] {
            for prefix in [
                "",
                "double a,double b,double c,double d,double e,double f,double g,double h,",
            ] {
                let arguments = if prefix.is_empty() {
                    ""
                } else {
                    "1,2,3,4,5,6,7,8,"
                };
                let source = format!(
                    "static void ignore({prefix}{real} _Complex z){{}} int main(void){{ {real} \
                     _Complex z; __real__ z=1; ignore({arguments}z); return 0; }}"
                );
                let text = lower_for(&source, target).unwrap();
                for abi in [false, true] {
                    let arena = Bump::new();
                    let scratch = Bump::new();
                    let mut module = parse_module(&arena, &text).unwrap();
                    if abi {
                        lower_abi(&mut module, target, &scratch).unwrap();
                    }
                    let mut host = DefaultHost::for_target(&scratch, target);
                    let outcome = run(&module, "main", &[], &mut host);
                    assert!(
                        matches!(outcome, Err(Trap::UndefinedBehavior(UbKind::Noundef, _))),
                        "{target:?} {real} abi={abi}: {outcome:?}\n{module}"
                    );
                }
            }
        }
    }
}

#[test]
fn complex_x87_memory_contract_excludes_padding() {
    for poison in [false, true] {
        for marked in [false, true] {
            let text = format!(
                "function @sink(ptr aggregate(size 32, align 16, complex, [0: f80, 16: f80]){}) \
                 -> i32 internal {{\nblock0(v0: ptr):\n v1 = iconst.i32 0\n return \
                 v1\n}}\nfunction @main() -> i32 external {{\n slot0 = stack_slot 32, align \
                 16\nblock0:\n v0 = stack_addr slot0\n v1 = iconst.i128 0\nstore.i128 v1, v0, \
                 align 16\n v2 = iconst.i64 16\n v3 = ptr_add v0, v2\nstore.i128 v1, v3, align \
                 16\n v4 = poison.i8\n v5 = iconst.i64 {}\nv6 = ptr_add v0, v5\n store.i8 v4, v6, \
                 align 1\nv7 = call @sink(v0)\n return v7\n}}\n",
                if marked { " noundef" } else { "" },
                if poison { 16 } else { 26 },
            );
            for abi in [false, true] {
                let arena = Bump::new();
                let scratch = Bump::new();
                let mut module = parse_module(&arena, &text).unwrap();
                if abi {
                    lower_abi(&mut module, Target::LinuxGnu, &scratch).unwrap();
                }
                let mut host = DefaultHost::new_in(&scratch);
                let outcome = run(&module, "main", &[], &mut host);
                if poison && marked {
                    assert!(
                        matches!(outcome, Err(Trap::UndefinedBehavior(UbKind::Noundef, _))),
                        "{outcome:?}"
                    );
                } else {
                    assert!(
                        matches!(
                            outcome,
                            Ok(Outcome {
                                termination: Termination::Returned(Some(RuntimeValue::Int(0))),
                                ..
                            })
                        ),
                        "{outcome:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn complex_result_pointer_contract_does_not_read_output() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        for poison_pointer in [false, true] {
            let text = format!(
                "function @produce(ptr result(size 16, align 8, complex, [0: f64, 8: f64]) \
                 noundef) internal {{\nblock0(v0: ptr):\n v1 = iconst.i128 0\n store.i128 v1, v0, \
                 align 8\n return\n}}\nfunction @main() -> i32 external {{\n slot0 = stack_slot \
                 16, align 8\nblock0:\n v0 = {}\n call @produce(v0)\n v1 = iconst.i32 0\n return \
                 v1\n}}\n",
                if poison_pointer {
                    "poison.ptr"
                } else {
                    "stack_addr slot0"
                },
            );
            for abi in [false, true] {
                // A register result eliminates the output pointer from
                // the physical signature; only memory transport retains
                // its incoming pointer contract.
                if poison_pointer && abi && target == Target::LinuxGnu {
                    continue;
                }
                let arena = Bump::new();
                let scratch = Bump::new();
                let mut module = parse_module(&arena, &text).unwrap();
                if abi {
                    lower_abi(&mut module, target, &scratch).unwrap();
                }
                assert!(verify_module(&module, module.profile(), &scratch).is_empty());
                let mut host = DefaultHost::for_target(&scratch, target);
                let outcome = run(&module, "main", &[], &mut host);
                if poison_pointer {
                    assert!(
                        matches!(outcome, Err(Trap::UndefinedBehavior(UbKind::Noundef, _))),
                        "{target:?} abi={abi}: {outcome:?}"
                    );
                } else {
                    assert!(
                        matches!(
                            outcome,
                            Ok(Outcome {
                                termination: Termination::Returned(Some(RuntimeValue::Int(0))),
                                ..
                            })
                        ),
                        "{target:?} abi={abi}: {outcome:?}\n{module}"
                    );
                }
            }
        }
    }
}

#[test]
fn complex_register_results_do_not_freeze_meaningful_bytes() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        let text = lower_for(
            "float _Complex f(float _Complex z){return z;} double _Complex g(double _Complex \
             z){return z;}",
            target,
        )
        .unwrap();
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse_module(&arena, &text).unwrap();
        lower_abi(&mut module, target, &scratch).unwrap();
        let mut llvm = String::new();
        crate::backend::llvm::emit_module(&module, target, &mut llvm).unwrap();
        assert!(!llvm.contains("freeze"), "{target:?}\n{llvm}");
    }
}

/// GCC reads a part of a volatile complex scalar in reverse storage order by
/// reading both parts, real first, and writes only the part; a part of a
/// complex scalar that is not volatile is read alone.
#[test]
fn volatile_reverse_complex_parts_read_both_parts() {
    let configuration = crate::configuration::CompilerConfiguration::default()
        .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc);
    let text = functions(
        &lower_with(
            "struct __attribute__((scalar_storage_order(\"big-endian\"))) S { volatile _Complex \
             float z; _Complex float w; };\nvoid f(struct S *s) { __imag__ s->z += 1.0f; }\nvoid \
             g(struct S *s) { __imag__ s->z = 1.0f; }\nfloat h(struct S *s) { return __imag__ \
             s->w; }",
            configuration,
        )
        .unwrap(),
    );
    let (f, rest) = text.split_once("function @g").unwrap();
    let (g, h) = rest.split_once("function @h").unwrap();
    assert_eq!(f.matches("load.i32 volatile").count(), 2, "{text}");
    assert_eq!(f.matches("store.i32 volatile").count(), 1, "{text}");
    assert_eq!(f.matches("bswap.i32").count(), 3, "{text}");
    assert_eq!(g.matches("load").count(), 0, "{text}");
    assert_eq!(g.matches("store.i32 volatile").count(), 1, "{text}");
    assert_eq!(h.matches("load.i32").count(), 1, "{text}");
}

/// A compound assignment, `++` or `--` of an atomic object no register
/// holds reads the object once: the operand's read seeds the
/// compare-exchange loop, as in GCC, where reading the object again would
/// be one more access to a volatile object. A 32-byte x87 `long double
/// _Complex` and a 32-byte GNU vector take the byte operations, which read
/// it twice before; the 16-byte `double _Complex` reads it as one `i128`.
/// C11: §6.5.16.2 paragraph 3, pp. 103-104; PDF pp. 121-122.
#[test]
fn an_atomic_update_reads_its_object_once() {
    let complex = ["x += 1;", "x++;", "--x;"];
    for (declaration, updates, loads) in [
        (
            "volatile _Atomic(long double _Complex) x;",
            &complex[..],
            "load_bytes",
        ),
        (
            "volatile _Atomic(double _Complex) x;",
            &complex[..],
            "load seq_cst",
        ),
        (
            "typedef int V __attribute__((vector_size(32))); volatile _Atomic V x; V y;",
            &["x += y;"][..],
            "load_bytes",
        ),
    ] {
        for update in updates {
            let module = lowered(&format!("{declaration} void f(void) {{ {update} }}"));
            assert_eq!(
                module.matches(loads).count(),
                1,
                "{declaration} {update}\n{module}"
            );
            assert!(
                module.contains("compare_exchange"),
                "{declaration} {update}"
            );
        }
    }
}

/// A 12-byte structure's atomic object is 16 bytes, as in GCC and Clang;
/// assignment, a read and an exchange move its 12 through a 16-byte copy,
/// never reading past the structure, as the interpreter checks. Members of
/// a packed structure, below the alignment of their size, take the same
/// byte operations.
#[test]
fn atomic_objects_larger_than_their_value_are_written_from_a_copy() {
    let text = lowered(
        "struct S { int a, b, c; }; _Atomic struct S r; struct __attribute__((packed)) P { char \
         tag; _Atomic long count; _Atomic struct S s; } p;\nint main(void) { struct S s = {1, 2, \
         3}; r = s; s = r; p.count = 5; p.count += 2; p.s = s; struct S t = \
         __c11_atomic_exchange(&p.s, s, 5); return s.c + t.c + (int)p.count; }",
    );
    let arena = Bump::new();
    let module = parse_module(&arena, &text).unwrap();
    let execution = Bump::new();
    let mut host = DefaultHost::new_in(&execution);
    let outcome = run(&module, "main", &[], &mut host).unwrap();
    assert_eq!(
        outcome.termination,
        Termination::Returned(Some(RuntimeValue::Int(13)))
    );
}

/// The legacy compare-and-swap builtins on a member below the alignment of
/// its size take the expected value itself, which the byte operation
/// compares from a buffer that ends holding the old value.
#[test]
fn legacy_compare_and_swap_of_a_packed_member_compares_a_value() {
    let text = lowered(
        "struct __attribute__((packed)) P { char tag; unsigned long long m; int i; } p = { 1, 7, \
         3 };\nint main(void) { int a = __sync_bool_compare_and_swap(&p.m, 7, 9); int b = \
         __sync_bool_compare_and_swap(&p.m, 7, 11); unsigned long long c = \
         __sync_val_compare_and_swap(&p.m, 9, 1ull << 40); int d = \
         __sync_val_compare_and_swap(&p.i, 4, 5); return a * 1000 + b * 100 + (int)c * 10 + \
         (int)(p.m >> 40) + d + p.i; }",
    );
    assert!(text.contains("compare_exchange_bytes"), "{text}");
    let arena = Bump::new();
    let module = parse_module(&arena, &text).unwrap();
    let execution = Bump::new();
    let mut host = DefaultHost::new_in(&execution);
    let outcome = run(&module, "main", &[], &mut host).unwrap();
    // 1000 (swapped) + 0 + 90 (old 9) + 1 (2^40 stored) + 3 (old) + 3.
    assert_eq!(
        outcome.termination,
        Termination::Returned(Some(RuntimeValue::Int(1097)))
    );
}

#[test]
fn complex_products_and_quotients_run_in_a_constant_mode() {
    // libgcc's routines compute in the mode installed, so in a constant
    // mode's scope each call is bracketed like an instruction that rounds.
    let text = functions(&lowered(
        "double _Complex f(double _Complex a, double _Complex b) {\n#pragma STDC FENV_ROUND \
         FE_UPWARD\nreturn a * b / b;\n}\ndouble _Complex g(double _Complex a, double _Complex b) \
         { return a * b; }",
    ));
    let lines = text.lines().collect::<Vec<_>>();
    for routine in ["__muldc3", "__divdc3"] {
        let call = lines
            .iter()
            .position(|line| line.contains(&format!("call @{routine}(")))
            .unwrap_or_else(|| panic!("no call of {routine}: {text}"));
        assert!(lines[call - 1].contains("set_rounding"), "{text}");
        assert!(lines[call + 1].contains("restore_rounding"), "{text}");
    }
    // Outside a constant mode's scope the call is a plain one.
    assert_eq!(text.matches("set_rounding").count(), 2, "{text}");
}

/// An address computed from an opaque `char *` holds no alignment of its
/// own: a structure pointer converted from it (libuv's `container_of`,
/// `(T *)((char *)q - offsetof(T, m))`) promises the structure's, so an
/// atomic member is exchanged by one instruction, as Clang does, rather
/// than through libatomic's generic routine, which the link then lacks.
/// Arithmetic on known storage keeps what the storage guarantees.
/// C99: §6.3.2.3 paragraph 7, pp. 47-48; PDF pp. 59-60.
#[test]
fn pointers_converted_from_opaque_arithmetic_promise_their_type() {
    let text = functions(&lowered(
        "struct q { struct q *next; }; struct h { int fd; struct q queue; int pending; };\nint \
         f(struct q *q) { struct h *h = (struct h *)((char *)q - __builtin_offsetof(struct h, \
         queue)); return __c11_atomic_exchange((_Atomic int *)&h->pending, 0, 5); }\nint g(char \
         *c) { return *(int *)(c + 4); }\nint k(void) { char b[16]; b[0] = 0; return *(int *)(b + \
         1); }",
    ));
    let function = |name: &str| {
        text.split("\n\n")
            .find(|section| section.contains(&format!("@{name}(")))
            .unwrap_or_else(|| panic!("no {name}: {text}"))
    };
    assert!(
        function("f").contains("atomic.i32 exchange seq_cst relaxed align 8"),
        "{text}"
    );
    assert!(!text.contains("exchange_bytes"), "{text}");
    assert!(function("g").contains("align 4"), "{text}");
    assert!(
        function("k").contains("load.i32") && function("k").contains("align 1"),
        "{text}"
    );
}
