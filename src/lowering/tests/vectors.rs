//! GNU vectors in memory, computed lane by lane, and passed at calls as
//! the claimed compiler's convention passes them.

use super::*;

/// The values the refusal once covered lower now: assignment copies the
/// object, a load through a vector pointer copies from it, a literal stores
/// its lanes and a subscript loads one lane at its offset, with the
/// alignment the offset leaves.
#[test]
fn vector_values_lower_in_memory() {
    for (source, wanted) in [
        (
            "typedef int V __attribute__((vector_size(16))); V x, y; void f(void) { x = y; }",
            "copy",
        ),
        (
            "typedef int V __attribute__((vector_size(16))); V x; void f(int *p) { x = *(V *)p; }",
            "copy",
        ),
        (
            "typedef char V __attribute__((vector_size(4))); char a[4]; void f(void) { *(V *)a = \
             (V){0, 1, 2, 3}; }",
            "store.i8",
        ),
        (
            "typedef int V __attribute__((vector_size(16))); V x; int f(void) { return x[2]; }",
            "load.i32 v3, align 8",
        ),
    ] {
        let text = functions(&lowered(source));
        assert!(text.contains(wanted), "{source}\n{text}");
    }
}

/// An operator works on each lane without the integer promotions and
/// without `nsw`; a comparison sign-extends its truth into a mask lane; a
/// scalar operand is converted once and stored into every lane.
#[test]
fn operators_work_lane_by_lane() {
    let text = functions(&lowered(
        "typedef signed char V __attribute__((vector_size(4)));\nV add(V a, V b) { return a + b; \
         }\nV less(V a, V b) { return a < b; }\nV splat(V a, signed char s) { return a * s; }",
    ));
    assert_eq!(text.matches("iadd.i8 v").count(), 4, "{text}");
    assert!(!text.contains("nsw"), "{text}");
    assert_eq!(text.matches("icmp.i8 slt").count(), 4, "{text}");
    assert_eq!(text.matches("sext.i8").count(), 4, "{text}");
    assert_eq!(text.matches("imul.i8").count(), 4, "{text}");
}

/// System V parameters and results record the registers each compiler
/// uses: one SSE register for 16 bytes, a general register for 4, and, for
/// Clang only, XMM0 and XMM1 for a 32-byte result and an integer for a
/// one-lane `float`, which GCC passes in memory.
#[test]
fn vector_parameters_record_each_compilers_registers() {
    use crate::configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    };
    let source = "typedef float V __attribute__((vector_size(16)));\ntypedef float W \
                  __attribute__((vector_size(32)));\ntypedef float S \
                  __attribute__((vector_size(4)));\ntypedef char C \
                  __attribute__((vector_size(4)));\nV f(V a) { return a; }\nW g(W b) { return b; \
                  }\nS h(S c) { return c; }\nC k(C c) { return c; }";
    for (identity, wanted) in [
        (
            CompilerIdentity::Clang,
            [
                "@f(ptr result(size 16, align 16, vector, [0: f128]), ptr aggregate(size 16, \
                 align 16, vector, [0: f128]) noundef)",
                "@g(ptr result(size 32, align 32, vector, [0: f128, 16: f128]), ptr \
                 aggregate(size 32, align 32, vector) noundef)",
                "@h(ptr result(size 4, align 4, vector, [0: i32]), ptr aggregate(size 4, align 4, \
                 vector, [0: i32]) noundef)",
                "@k(ptr result(size 4, align 4, vector, [0: i32]), ptr aggregate(size 4, align 4, \
                 vector, [0: i32]) noundef)",
            ],
        ),
        (
            CompilerIdentity::Gcc,
            [
                "@f(ptr result(size 16, align 16, vector, [0: f128]), ptr aggregate(size 16, \
                 align 16, vector, [0: f128]) noundef)",
                "@g(ptr result(size 32, align 32, vector), ptr aggregate(size 32, align 32, \
                 vector) noundef)",
                "@h(ptr result(size 4, align 4, vector), ptr aggregate(size 4, align 4, vector) \
                 noundef)",
                "@k(ptr result(size 4, align 4, vector, [0: i32]), ptr aggregate(size 4, align 4, \
                 vector, [0: i32]) noundef)",
            ],
        ),
    ] {
        let configuration = CompilerConfiguration::default().with_compiler_identity(identity);
        let text = lower_with(source, configuration).expect("lowers");
        for signature in wanted {
            assert!(
                text.contains(signature),
                "{identity:?}: {signature}\n{text}"
            );
        }
    }
}

/// A configuration claiming `compiler` with `options` on the command line.
fn with_options(
    compiler: crate::configuration::CompilerIdentity,
    options: &[&str],
) -> crate::configuration::CompilerConfiguration {
    let configuration =
        crate::configuration::CompilerConfiguration::default().with_compiler_identity(compiler);
    let mut code = configuration.code_options();
    code.x86_features = crate::target::X86Features::from_options(
        &options.iter().copied(),
        compiler != crate::configuration::CompilerIdentity::Gcc,
    );
    configuration.with_code_options(code)
}

/// With AVX, vectors of 32 bytes and the records each compiler lets wrap one
/// travel whole, as `gcc -mavx2 -S` and `clang -mavx2 -S` were measured to pass
/// them; the rest stay in memory. Without AVX nothing does.
#[test]
fn avx_lets_vectors_and_their_wrappers_travel_whole() {
    use crate::configuration::CompilerIdentity;
    let types = "typedef int V __attribute__((vector_size(32))); typedef double D                  __attribute__((vector_size(32))); typedef int W __attribute__((vector_size(16)));                  typedef int N __attribute__((vector_size(8))); typedef double L                  __attribute__((vector_size(8))); typedef __int128 T                  __attribute__((vector_size(32))); ";
    // The declarator of `x`, and whether GCC and Clang pass it whole.
    for (declaration, gcc, clang) in [
        ("V x", true, true),
        ("T x", false, false),
        ("struct { V v; } x", true, true),
        ("struct { struct { V v; } s; } x", true, true),
        ("struct { D v[1]; } x", true, true),
        ("struct { union { D v; } u; } x", true, true),
        ("struct { V v; int :0; } x", true, true),
        ("struct __attribute__((packed)) { V v; } x", true, true),
        ("struct { V v; int z[0]; } x", true, false),
        ("struct { V v; int z[]; } x", true, false),
        ("struct { V v; struct {} e; } x", true, false),
        ("struct { struct {} e; V v; } x", true, false),
        ("struct { W a; W b; } x", false, false),
        ("struct { double a[4]; } x", false, false),
        ("struct { V v; int i; } x", false, false),
        ("union { V v; float f; } x", true, true),
        ("union { D v; N n; } x", true, true),
        ("union { D v; W w; } x", true, true),
        ("union { __float128 q; D v; } x", true, true),
        ("union { D v; _Complex float c; } x", true, true),
        ("union { D v; L l; } x", false, false),
        ("union { D v; int i; } x", false, false),
        ("union { D v; double d[2]; } x", false, false),
        ("union { D v; _Complex double c; } x", false, false),
        ("union { D v; long double l; } x", false, false),
        ("union { D v; double d[4]; } x", false, true),
        ("union { W a[2]; D v; } x", false, true),
        ("union { V v; int a[8]; } x", false, true),
        ("union { D v; struct { double d[4]; } s; } x", false, false),
        ("union { char c[32]; float f[8]; } x", false, false),
    ] {
        for (compiler, wanted) in [
            (CompilerIdentity::Gcc, gcc),
            (CompilerIdentity::Clang, clang),
        ] {
            let source = format!("{types}void f({declaration}) {{ (void)&x; }}");
            let text = lower_with(&source, with_options(compiler, &["-mavx2"])).expect("lowers");
            assert_eq!(
                text.contains(", wide"),
                wanted,
                "{compiler:?} {declaration}\n{text}"
            );
            let text = lower_with(&source, with_options(compiler, &[])).expect("lowers");
            assert!(
                !text.contains(", wide"),
                "{compiler:?} {declaration}\n{text}"
            );
        }
    }
}

/// A variadic function's named vector of 32 bytes, and a record that would
/// travel whole, go in memory under Clang's rules even with AVX: LLVM's
/// convention (`CC_X86_64_C`'s `CCIfNotVarArg`) keeps them on the stack, as
/// `clang -mavx -S` passes them. Its result still travels whole, and a
/// function that is not variadic keeps its YMM argument.
#[test]
fn variadic_functions_keep_32_byte_vector_arguments_in_memory_under_clang() {
    use crate::configuration::CompilerIdentity;
    let types = "typedef int V __attribute__((vector_size(32))); ";
    for (declaration, wide) in [
        ("void f(V x, ...) { (void)&x; }", false),
        (
            "void f(int k, struct { V v; } x, ...) { (void)k; (void)&x; }",
            false,
        ),
        ("V f(int k, ...) { V r = { k }; return r; }", true),
        ("void f(V x) { (void)&x; }", true),
    ] {
        let source = format!("{types}{declaration}");
        let text = lower_with(&source, with_options(CompilerIdentity::Clang, &["-mavx2"]))
            .expect("lowers");
        assert_eq!(text.contains(", wide"), wide, "{declaration}\n{text}");
    }
}

/// The stack slot of a variadic function's named argument that AVX would
/// pass whole is aligned to the vector's size under Clang's rules, even
/// where a typedef lowers the vector's C alignment or a record wraps it:
/// LLVM places the `<8 x i32>` Clang passes at a 32-byte boundary (`clang
/// -mavx -S`: after seven `int` arguments, at offset 32 rather than 8).
#[test]
fn variadic_wide_arguments_take_a_slot_aligned_to_the_vector() {
    use crate::configuration::CompilerIdentity;
    let types = "typedef int V8 __attribute__((vector_size(32), aligned(8))); struct W { V8 v; }; ";
    for declaration in [
        "void f(int a, struct W x, ...) { (void)a; (void)&x; }",
        "void f(int a, V8 x, ...) { (void)a; (void)&x; }",
    ] {
        let source = format!("{types}{declaration}");
        let text = lower_with(&source, with_options(CompilerIdentity::Clang, &["-mavx2"]))
            .expect("lowers");
        let line = text
            .lines()
            .find(|line| line.starts_with("function @f("))
            .expect("signature");
        assert!(
            line.contains("size 32, align 32") && !line.contains(", wide"),
            "{declaration}\n{line}"
        );
    }
}

/// A vector member at an offset that is not a multiple of its size makes
/// the record unaligned, and so memory, under both identities, even where a
/// typedef lowers the vector's alignment to make the offset legal: Clang
/// judges the offset by the canonical type's alignment and GCC also passes
/// such a record in memory (`clang -S -emit-llvm`, `gcc -S`).
#[test]
fn under_aligned_vector_members_make_records_unaligned() {
    use crate::configuration::CompilerIdentity;
    let types = "typedef int V2 __attribute__((vector_size(8), aligned(4))); typedef short S2 \
                 __attribute__((vector_size(4), aligned(2))); ";
    for (declaration, unaligned) in [
        ("struct { int a; V2 v; } x", true),
        ("struct { char c; S2 v; } x", true),
        ("struct { V2 v; int a; } x", false),
    ] {
        for compiler in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
            let source = format!("{types}void f({declaration}) {{ (void)&x; }}");
            let text = lower_with(&source, with_options(compiler, &[])).expect("lowers");
            assert_eq!(
                text.contains("unaligned"),
                unaligned,
                "{compiler:?} {declaration}\n{text}"
            );
        }
    }
}

/// Under Clang's rules a record with an atomic member is memory even where
/// AVX would otherwise pass it whole, at any depth and in a union; GCC
/// classifies the atomic vector as the vector (`clang -mavx -S` and `gcc
/// -mavx -S`).
#[test]
fn atomic_members_keep_wide_records_in_memory_under_clang() {
    use crate::configuration::CompilerIdentity;
    let types = "typedef int V __attribute__((vector_size(32))); ";
    for (declaration, clang_wide, gcc_wide) in [
        ("struct { _Atomic(V) v; } x", false, true),
        ("struct { struct { _Atomic(V) v; } s; } x", false, true),
        ("union { _Atomic(V) v; V w; } x", false, true),
        ("struct { _Atomic(V) v[1]; } x", false, true),
        ("struct { V v; } x", true, true),
    ] {
        for (compiler, wanted) in [
            (CompilerIdentity::Clang, clang_wide),
            (CompilerIdentity::Gcc, gcc_wide),
        ] {
            let source = format!("{types}void f({declaration}) {{ (void)&x; }}");
            let text = lower_with(&source, with_options(compiler, &["-mavx2"])).expect("lowers");
            assert_eq!(
                text.contains(", wide"),
                wanted,
                "{compiler:?} {declaration}\n{text}"
            );
        }
    }
}

/// With AVX both compilers return 32 bytes in a register of their own, and
/// Clang 64 bytes in two; on Windows Clang's are the only ones measured.
#[test]
fn avx_vector_results_follow_each_compiler() {
    use crate::configuration::CompilerIdentity;
    let source = "typedef int V __attribute__((vector_size(32))); typedef int W \
                  __attribute__((vector_size(64))); V f(V *p) { return *p; } W g(W *p) { return \
                  *p; }";
    let result = |bytes: u32, wide: bool, align: u32| {
        format!(
            "ptr result(size {bytes}, align {align}, vector{})",
            if wide { ", wide" } else { "" }
        )
    };
    let gcc = lower_with(source, with_options(CompilerIdentity::Gcc, &["-mavx2"])).expect("lowers");
    assert!(gcc.contains(&result(32, true, 32)), "{gcc}");
    assert!(gcc.contains(&result(64, false, 64)), "{gcc}");
    let clang =
        lower_with(source, with_options(CompilerIdentity::Clang, &["-mavx2"])).expect("lowers");
    assert!(clang.contains(&result(32, true, 32)), "{clang}");
    assert!(clang.contains(&result(64, true, 64)), "{clang}");
}

/// What a `target` attribute or an option bcc only warns about would change
/// across objects is refused, and what stays among bcc's own functions isn't.
#[test]
fn foreign_vector_conventions_are_refused() {
    use crate::configuration::CompilerIdentity;
    let refused = |source: &str, compiler, options: &[&str], part: &str| {
        let errors = lower_with(
            &format!("typedef int V __attribute__((vector_size(32))); {source}"),
            with_options(compiler, options),
        )
        .expect_err(&format!("{source} {compiler:?} {options:?}"));
        assert!(
            errors.iter().any(|error| error.contains(part)),
            "{errors:?}"
        );
    };
    let accepted = |source: &str, compiler, options: &[&str]| {
        let lowered = lower_with(
            &format!("typedef int V __attribute__((vector_size(32))); {source}"),
            with_options(compiler, options),
        );
        assert!(lowered.is_ok(), "{source}: {lowered:?}");
    };
    for compiler in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        let foreign = "ignores, changes how it travels";
        let definition = "V f(V a) { return a; }";
        // AVX512F is the command line's (`docs/design/avx512.md`); FP16 is an
        // option bcc only warns about.
        accepted(definition, compiler, &["-mavx512f"]);
        refused(definition, compiler, &["-mavx512fp16"], foreign);
        // A named processor is modelled: its AVX2 passes the vector in a
        // YMM register as the reference does.
        accepted(definition, compiler, &["-march=haswell"]);
        accepted(definition, compiler, &["-mavx512f", "-mno-avx"]);
        accepted(definition, compiler, &["-march=haswell", "-march=x86-64"]);
        let local = "static V f(V a) { return a; } V *g(V *p) { *p = f(*p); return p; }";
        accepted(local, compiler, &["-mavx512f"]);
        // An address taken reaches other objects, whatever the linkage.
        for escaping in [
            "static V f(V a) { return a; } V (*p)(V) = f;",
            "static V f(V a) { return a; } V (*g(void))(V) { return f; }",
            "void e(V (*)(V)); static V f(V a) { return a; } void g(void) { e(&f); }",
        ] {
            refused(escaping, compiler, &["-mavx512fp16"], foreign);
            accepted(escaping, compiler, &["-mavx2"]);
            accepted(escaping, compiler, &["-mavx512f"]);
        }
        // An option outside the table leaves AVX on until AVX goes, or until
        // its own later opposite.
        for options in [
            &["-mavx512fp16", "-mno-avx512bw"][..],
            &["-mxop", "-mno-fma4"],
            &["-mavx512fp16", "-mno-avx2"],
            &["-mavx512fp16", "-mno-avx", "-mavx"],
            &["-mno-avx", "-mavx512fp16"],
        ] {
            refused(definition, compiler, options, foreign);
        }
        for options in [
            &["-mavx512f", "-mno-avx512f"][..],
            &["-mavx512f", "-mno-sse4.2"],
            &["-mavx512f", "-mno-avx512bw"],
            &["-mavx512bw", "-mno-avx512f"],
            &["-mavx256-split-unaligned-load"],
        ] {
            accepted(definition, compiler, options);
        }
        // A function whose attribute turns AVX on passes its vectors as its
        // own compiler does: GCC in YMM registers, Clang the argument in
        // memory and the result in YMM0.
        let target = "__attribute__((target(\"avx2\"))) V f(V a) { return a; }";
        let text = lower_with(
            &format!("typedef int V __attribute__((vector_size(32))); {target}"),
            with_options(compiler, &[]),
        )
        .expect(target);
        let argument = if compiler == CompilerIdentity::Gcc {
            "ptr aggregate(size 32, align 32, vector, wide)"
        } else {
            "ptr aggregate(size 32, align 32, vector) noundef"
        };
        assert!(
            text.contains("ptr result(size 32, align 32, vector, wide)") && text.contains(argument),
            "{text}"
        );
        accepted(target, compiler, &["-mavx2"]);
        // Its callers need AVX to pass them so, through a pointer too.
        let declared = "__attribute__((target(\"avx2\"))) V f(V);";
        refused(
            &format!("{declared} V *g(V *p) {{ *p = f(*p); return p; }}"),
            compiler,
            &[],
            "between functions of which only one has AVX",
        );
        accepted(
            &format!("{declared} __attribute__((target(\"avx\"))) void g(V *p) {{ *p = f(*p); }}"),
            compiler,
            &[],
        );
        accepted(
            "__attribute__((target(\"avx2\"))) void g(V (*f)(V), V *p) { *p = f(*p); }",
            compiler,
            &[],
        );
        let target = "__attribute__((target(\"no-avx\"))) V f(V a) { return a; }";
        refused(target, compiler, &["-mavx2"], foreign);
        accepted(target, compiler, &[]);
        // A static callee's vectors travel in memory, which GCC's rule lets
        // be; Clang's refuses the call by the vector's type.
        let local = "__attribute__((target(\"avx2\"))) static V f(V a) { return a; } V *g(V *p) { \
                     *p = f(*p); return p; }";
        if compiler == CompilerIdentity::Gcc {
            accepted(local, compiler, &[]);
        } else {
            refused(
                local,
                compiler,
                &[],
                "between functions of which only one has AVX",
            );
        }
        // Turning AVX off moves a static function's vectors out of the YMM
        // registers bcc's own calls pass them in.
        let narrowed = "__attribute__((target(\"no-avx\"))) static V f(V a) { return a; } V *g(V \
                        *p) { *p = f(*p); return p; }";
        refused(
            narrowed,
            compiler,
            &["-mavx2"],
            "turns AVX off (of 32 bytes or more)",
        );
        accepted(narrowed, compiler, &[]);
        let escaping =
            "__attribute__((target(\"avx2\"))) static V f(V a) { return a; } V (*p)(V) = f;";
        accepted(escaping, compiler, &[]);
        let call = "V e(V); __attribute__((target(\"avx2\"))) void g(V *p) { *p = e(*p); }";
        // Clang's rule refuses the call by the vector's type; GCC's, which
        // only warns, by the caller's attribute moving the vector.
        if compiler == CompilerIdentity::Gcc {
            refused(call, compiler, &[], foreign);
        } else {
            refused(
                call,
                compiler,
                &[],
                "between functions of which only one has AVX",
            );
        }
        accepted(
            "__attribute__((target(\"avx2\"))) int f(int a) { return a; }",
            compiler,
            &[],
        );
    }
    let variadic = "int f(int n, V a, ...) { return a[n]; }";
    let named = "a named vector parameter of 32 or 64 bytes";
    refused(variadic, CompilerIdentity::Gcc, &["-mavx2"], named);
    accepted(variadic, CompilerIdentity::Clang, &["-mavx2"]);
    accepted(variadic, CompilerIdentity::Gcc, &[]);
    // A `target` attribute that turns AVX on gives GCC's named vector YMM0
    // as the command line does, in the definition and in each call.
    let variadic = "__attribute__((target(\"avx\"))) V f(V a, int n, ...) { return a; }";
    refused(variadic, CompilerIdentity::Gcc, &[], named);
    accepted(variadic, CompilerIdentity::Clang, &[]);
    let call = "__attribute__((target(\"avx\"))) V f(V, int, ...); \
                __attribute__((target(\"avx\"))) void g(V *p) { *p = f(*p, 1, *p); }";
    refused(call, CompilerIdentity::Gcc, &[], named);
    accepted(call, CompilerIdentity::Clang, &[]);
    let pointer =
        "__attribute__((target(\"avx\"))) void g(V (*f)(V, int, ...), V *p) { *p = f(*p, 0); }";
    refused(pointer, CompilerIdentity::Gcc, &[], named);
    accepted(pointer, CompilerIdentity::Clang, &[]);
    // Without a prototype every argument is named: GCC's caller with AVX
    // passes the vector in YMM0, as a callee whose attribute turns AVX on
    // takes it.
    accepted(
        "__attribute__((target(\"avx\"))) V f(); __attribute__((target(\"avx\"))) void g(V *p) { \
         *p = f(*p); }",
        CompilerIdentity::Gcc,
        &[],
    );
    refused(
        "V e(); __attribute__((target(\"avx\"))) void g(V *p) { *p = e(*p); }",
        CompilerIdentity::Gcc,
        &[],
        "ignores, changes how it travels",
    );
    accepted(
        "static int f(int n, V a, ...) { return a[n]; } int g(V *p) { return f(0, *p); }",
        CompilerIdentity::Gcc,
        &["-mavx2"],
    );
    for escaping in [
        "static int f(V a, ...) { return a[7]; } int (*p)(V, ...) = f;",
        "int e(int (*)(V, ...)); static int f(V a, ...) { return a[7]; } int g(void) { return \
         e(f); }",
    ] {
        refused(escaping, CompilerIdentity::Gcc, &["-mavx2"], named);
        accepted(escaping, CompilerIdentity::Clang, &["-mavx2"]);
    }
    // XSAVE: AVX needs it in GCC only.
    let definition = "V f(V a) { return a; }";
    let foreign = "ignores, changes how it travels";
    refused(
        definition,
        CompilerIdentity::Clang,
        &["-mavx512fp16", "-mno-xsave"],
        foreign,
    );
    accepted(
        definition,
        CompilerIdentity::Gcc,
        &["-mavx512fp16", "-mno-xsave"],
    );
    // A `target` string ends at a NUL, as GCC reads it.
    refused(
        "__attribute__((target(\"no-avx\\0junk\"))) V f(V a) { return a; }",
        CompilerIdentity::Gcc,
        &["-mavx2"],
        foreign,
    );
}

/// A function whose `target` attribute turns AVX on returns a record
/// holding a 32-byte vector as GCC does, in YMM0, but as Clang does, in
/// memory, where it returns the bare vector in YMM0.
#[test]
fn avx_target_record_results_follow_each_compiler() {
    use crate::configuration::CompilerIdentity;
    let source = "typedef float V __attribute__((vector_size(32))); struct w { V v; }; \
                  __attribute__((target(\"avx\"))) struct w f(struct w *p) { return *p; } \
                  __attribute__((target(\"avx\"))) V g(V *p) { return *p; }";
    for (compiler, record) in [
        (CompilerIdentity::Gcc, "ptr result(size 32, align 32, wide)"),
        (CompilerIdentity::Clang, "ptr result(size 32, align 32)"),
    ] {
        let text = lower_with(source, with_options(compiler, &[])).expect("lowers");
        assert!(text.contains(record), "{compiler:?}\n{text}");
        assert!(
            text.contains("ptr result(size 32, align 32, vector, wide)"),
            "{compiler:?}\n{text}"
        );
    }
}

/// Clang's elementwise builtins work lane by lane, or on a scalar: `max`
/// compares each lane by its signedness and selects; signed `sub_sat`
/// detects overflow in the operands' width and clamps; `sqrt` is the named
/// square root; `long double`'s `abs` clears the sign byte in memory.
#[test]
fn elementwise_builtins_expand_lane_by_lane() {
    for (source, wanted) in [
        (
            "typedef int V __attribute__((vector_size(16))); V f(V a, V b) { return \
             __builtin_elementwise_max(a, b); }",
            "icmp.i32 sgt",
        ),
        (
            "typedef unsigned char V __attribute__((vector_size(16))); V f(V a, V b) { return \
             __builtin_elementwise_add_sat(a, b); }",
            "icmp.i8 ult",
        ),
        (
            "typedef short V __attribute__((vector_size(16))); V f(V a, V b) { return \
             __builtin_elementwise_sub_sat(a, b); }",
            "xor.i16",
        ),
        // Every operand is loaded, not only the first.
        (
            "int f(const int *p, int b) { return __builtin_elementwise_max(p[1], b); }",
            "icmp.i32 sgt",
        ),
        (
            "__int128 f(__int128 a, __int128 b) { return __builtin_elementwise_add_sat(a, b); }",
            "iconst.i128 170141183460469231731687303715884105727",
        ),
        (
            "__int128 f(__int128 a, __int128 b) { return __builtin_elementwise_sub_sat(a, b); }",
            "iconst.i128 -170141183460469231731687303715884105728",
        ),
        (
            "long double f(long double x) { return __builtin_elementwise_abs(x); }",
            "store.i8",
        ),
        (
            "long double f(void) { return __builtin_nondeterministic_value((long double)0); }",
            "fconst.f80",
        ),
        (
            "double f(double x) { return __builtin_elementwise_sqrt(x); }",
            "intrinsic x86.sqrtsd",
        ),
        (
            "int f(int *p) { return __builtin_nontemporal_load(p); }",
            "load.i32",
        ),
    ] {
        let text = functions(&lowered(source));
        assert!(text.contains(wanted), "{source}\n{text}");
    }
}

/// Brace elision reaches a vector member's lanes as it reaches an array's
/// elements, as GCC and Clang initialize them, in every form an initializer
/// takes: a compound literal, an automatic or `static` object, designators,
/// nested records, arrays of records, assignment of a compound literal and
/// a record returned by value. Each identity lowers the program, and each
/// check sets its own bit of the status if it fails.
/// C99: §6.7.8 paragraph 20, p. 127; PDF p. 139.
#[test]
fn brace_elision_places_vector_lanes_as_array_elements() {
    use crate::{
        backend::interpreter::{
            Outcome,
            RuntimeValue,
            Termination,
            run_text,
        },
        configuration::CompilerIdentity,
    };
    let source = "typedef int V4 __attribute__((vector_size(16)));
typedef int V8 __attribute__((vector_size(32)));
typedef int V16 __attribute__((vector_size(64)));
struct A { V16 v; int x; };
struct B { V8 v; int x; };
struct C { V4 v; int x; };
struct N { int k; struct A a; };
static struct A s = {1, 2, 3};
struct A arr[2] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18};
struct A ret(int k) { return (struct A){k, k + 1}; }
int main(void) {
  struct A z = (struct A){0};
  struct B b = {1, 2, 3, 4, 5, 6, 7, 8, 9};
  struct C c4 = {1, 2, 3, 4, 5};
  struct A d = {.v = {1, 2}, .x = 3};
  struct N n = {1, 2, 3};
  static struct B sb = {1};
  struct A c;
  c = (struct A){5, 6};
  struct A r = ret(7);
  int bad = 0;
  bad |= (z.v[0] | z.v[15] | z.x) != 0;
  bad |= ((b.v[7] != 8) | (b.x != 9)) << 1;
  bad |= ((c4.v[3] != 4) | (c4.x != 5)) << 2;
  bad |= ((d.v[1] != 2) | (d.v[2] != 0) | (d.x != 3)) << 3;
  bad |= ((n.k != 1) | (n.a.v[0] != 2) | (n.a.v[1] != 3) | (n.a.x != 0)) << 4;
  bad |= ((s.v[2] != 3) | (s.x != 0)) << 5;
  bad |= ((arr[0].v[15] != 16) | (arr[0].x != 17) | (arr[1].v[0] != 18)) << 6;
  bad |= ((sb.v[0] != 1) | (sb.v[1] != 0)) << 7;
  bad |= ((c.v[1] != 6) | (c.v[2] != 0)) << 8;
  bad |= ((r.v[0] != 7) | (r.v[1] != 8) | (r.x != 0)) << 9;
  return bad;
}";
    for identity in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
        for options in [&[][..], &["-mavx2"], &["-mavx512f"]] {
            let ir = lower_with(source, with_options(identity, options))
                .unwrap_or_else(|errors| panic!("{identity:?} {options:?}: {errors:?}"));
            let run = run_text(&ir, "main");
            let status = match run.result {
                | Ok(Outcome {
                    termination: Termination::Returned(Some(RuntimeValue::Int(bits))),
                    ..
                }) => bits,
                | other => panic!("{identity:?} {options:?}: {other:?}\n{ir}"),
            };
            assert_eq!(status, 0, "{identity:?} {options:?}\n{ir}");
        }
    }
}

/// Without AVX Clang still returns a 64-byte vector whole, as LLVM returns
/// `<16 x i32>` in XMM0 to XMM3, and GCC returns it in memory; records
/// holding one stay in memory for both.
/// Measured with the pinned Clang 23.1.5 and GCC 14 (`-S`).
#[test]
fn clang_returns_64_byte_vectors_whole_without_avx() {
    use crate::configuration::CompilerIdentity;
    let source = "typedef int W __attribute__((vector_size(64))); struct S { W v; }; W g(W *p) { \
                  return *p; } struct S h(struct S *p) { return *p; }";
    let clang = lower_with(source, with_options(CompilerIdentity::Clang, &[])).expect("lowers");
    assert!(
        clang.contains("ptr result(size 64, align 64, vector, wide)"),
        "{clang}"
    );
    assert_eq!(clang.matches("wide").count(), 1, "{clang}");
    let gcc = lower_with(source, with_options(CompilerIdentity::Gcc, &[])).expect("lowers");
    assert!(!gcc.contains("wide"), "{gcc}");
}

/// On Windows x64 a named vector of 32 or 64 bytes that the function's
/// registers split travels whole, as Clang passes it and LLVM then passes
/// one reference per XMM or YMM register's worth, under either identity, and
/// one they don't split stays one reference, as LLVM passes it too; a
/// 64-byte result travels whole. Among the `...` a call is refused where the
/// caller's registers split the vector, since Clang's `va_arg` reads one
/// reference there, and compiles where they do not.
/// Measured with the pinned Clang 23.1.5 (`--target=x86_64-pc-windows-msvc
/// -S`).
#[test]
fn win64_vectors_travel_whole_as_clang_passes_them() {
    use crate::configuration::CompilerIdentity;
    let windows = |identity, options: &[&str]| {
        with_options(identity, options).with_target(Target::WindowsMsvc)
    };
    let named = "typedef int V __attribute__((vector_size(32))); typedef int W \
                 __attribute__((vector_size(64))); int f(V a, W b) { return a[0] + b[0]; } W g(W \
                 *p) { return *p; }";
    let variadic = |ty: &str| {
        format!(
            "typedef int V __attribute__((vector_size(32))); typedef int W \
             __attribute__((vector_size(64))); int h(int, ...); int c({ty} *p) {{ return h(1, \
             *p); }}"
        )
    };
    for identity in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
        for options in [&[][..], &["-mavx2"], &["-mavx512f"]] {
            let text = lower_with(named, windows(identity, options))
                .unwrap_or_else(|errors| panic!("{identity:?} {options:?}: {errors:?}"));
            // The 32-byte argument without AVX, the 64-byte one without
            // AVX512F, and the result.
            let wide = match options.first() {
                | None => 3,
                | Some(&"-mavx2") => 2,
                | _ => 1,
            };
            assert_eq!(
                text.matches("vector, wide)").count(),
                wide,
                "{identity:?} {options:?}\n{text}"
            );
            for (ty, split) in [
                ("V", options.is_empty()),
                ("W", options.first() != Some(&"-mavx512f")),
            ] {
                let lowered = lower_with(&variadic(ty), windows(identity, options));
                if split {
                    let errors = lowered.expect_err(&format!("{identity:?} {options:?} {ty}"));
                    assert!(
                        errors
                            .iter()
                            .any(|error| error.contains("variadic argument on Windows x64")),
                        "{errors:?}"
                    );
                } else if let Err(errors) = lowered {
                    panic!("{identity:?} {options:?} {ty}: {errors:?}");
                }
            }
        }
    }
}

/// Clang returns a vector whole when four of the function's widest
/// registers hold it, 128 bytes in YMM0 to YMM3 with AVX and 256 bytes in
/// ZMM0 to ZMM3 with AVX512F, and a larger one through memory, as LLVM
/// demotes it; GCC returns any vector of more than 64 bytes through memory.
/// Measured with the pinned Clang 23.1.5 and GCC 14 (`-S`).
#[test]
fn clang_returns_what_four_registers_hold_whole() {
    use crate::configuration::CompilerIdentity;
    let source = |bytes: u32| {
        format!("typedef int V __attribute__((vector_size({bytes}))); V f(V *p) {{ return *p; }}")
    };
    for (bytes, options, whole) in [
        (128, &[][..], false),
        (128, &["-mavx2"], true),
        (128, &["-mavx512f"], true),
        (256, &["-mavx2"], false),
        (256, &["-mavx512f"], true),
        (512, &["-mavx512f"], false),
    ] {
        let clang = lower_with(
            &source(bytes),
            with_options(CompilerIdentity::Clang, options),
        )
        .expect("lowers");
        assert_eq!(
            clang.contains(", vector, wide)"),
            whole,
            "{bytes} {options:?}\n{clang}"
        );
        let gcc = lower_with(&source(bytes), with_options(CompilerIdentity::Gcc, options))
            .expect("lowers");
        assert!(!gcc.contains("wide"), "{bytes} {options:?}\n{gcc}");
    }
}

/// Between a function with AVX2 and one without, a vector result that
/// neither returns in registers (256 bytes: more than four YMM registers)
/// travels alike and the call compiles, as Clang's own build is right; one
/// the two return differently (128 bytes: memory against YMM0 to YMM3) is
/// refused, as Clang's build returns wrong values.
#[test]
fn mixed_feature_calls_refuse_only_results_returned_differently() {
    use crate::configuration::CompilerIdentity;
    let call = |bytes: u32| {
        format!(
            "typedef int V __attribute__((vector_size({bytes}))); \
             __attribute__((target(\"avx2\"))) V f(void); void g(V *p) {{ *p = f(); }}"
        )
    };
    if let Err(errors) = lower_with(&call(256), with_options(CompilerIdentity::Clang, &[])) {
        panic!("256: {errors:?}");
    }
    let errors = lower_with(&call(128), with_options(CompilerIdentity::Clang, &[]))
        .expect_err("128 is refused");
    assert!(
        errors
            .iter()
            .any(|error| error.contains("only one has AVX")),
        "{errors:?}"
    );
}
