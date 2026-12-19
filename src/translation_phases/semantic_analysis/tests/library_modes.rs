//! Hosted prototype inference and explicit GNU library aliases.
//! C99: §5.1.2.1p1, p. 11; PDF p. 23.
use super::*;
use crate::configuration::{
    CompilerConfiguration,
    CompilerIdentity,
    ExtensionPolicy,
};

#[test]
fn implicit_library_prototypes_require_hosted_mode() {
    for hosted in [false, true] {
        let configuration =
            CompilerConfiguration::new(CStandard::C89, ExtensionPolicy::Allow).with_hosted(hosted);
        with_configuration(
            "int f(void){return strlen(7);} int strlen(int x){return x+1;}",
            configuration,
            |context, unit| {
                let binding = unit
                    .bindings
                    .iter()
                    .find(|b| context.string_cache.at(b.name.name) == "strlen")
                    .unwrap();
                let TypeKind::Function {
                    result,
                    parameters,
                    prototype,
                    ..
                } = unit.types.nodes[binding.ty.index]
                else {
                    panic!("function declaration");
                };
                assert_eq!(prototype, hosted);
                assert_eq!(parameters.len(), usize::from(hosted));
                assert_eq!(
                    unit.types.nodes[result.index],
                    TypeKind::Scalar(if hosted {
                        unit.types.target.size_t
                    } else {
                        Scalar::Int
                    })
                );
                let errors = context.take_pending_errors();
                assert_eq!(unit.errors > 0, hosted, "{errors:?}");
                assert_eq!(
                    errors.iter().any(|e| matches!(
                        e,
                        TranslationError::Semantic(SemanticError {
                            kind: SemanticErrorKind::ImplicitLibraryFunction(_),
                            ..
                        })
                    )),
                    hosted
                );
                assert_eq!(
                    errors.iter().any(|e| matches!(
                        e,
                        TranslationError::Semantic(SemanticError {
                            kind: SemanticErrorKind::PointerConstraint(
                                crate::configuration::DiagnosticGroup::IntConversion
                            ),
                            ..
                        })
                    )),
                    hosted
                );
            },
        );
        // Explicit reserved aliases still exist under -ffreestanding, as in
        // GCC Library Builtins; only implicit ordinary names need hosting.
        with_configuration(
            "int f(void){return __builtin_strlen(7);}",
            configuration,
            |context, unit| {
                assert!(unit.errors > 0, "{:?}", context.take_pending_errors());
            },
        );
    }
}

/// The spelled type of each implicitly declared library function in
/// `source`, in order and each followed by `|`, the count of plain implicit
/// declarations, and every other diagnostic's kind.
fn implicit_declarations(
    source: &str,
    configuration: CompilerConfiguration,
) -> (String, usize, Vec<SemanticErrorKind>) {
    let mut result = (String::new(), 0, Vec::new());
    with_configuration(source, configuration, |context, _| {
        for error in context.take_pending_errors() {
            let TranslationError::Semantic(error) = error else {
                continue;
            };
            match error.kind {
                | SemanticErrorKind::ImplicitLibraryFunction(spelling) => {
                    result.0.push_str(context.string_cache.at(spelling));
                    result.0.push('|');
                },
                | SemanticErrorKind::ImplicitFunctionDeclaration => result.1 += 1,
                | kind => result.2.push(kind),
            }
        }
    });
    result
}

fn identity(identity: CompilerIdentity, standard: CStandard, gnu: bool) -> CompilerConfiguration {
    CompilerConfiguration::new(standard, ExtensionPolicy::Allow)
        .with_gnu_extensions(gnu)
        .with_compiler_identity(identity)
}

/// The stream output functions as library builtins. GCC 14 types the
/// stream `void *` (`builtins.def`'s `BT_FILEPTR`), so an undeclared call
/// takes the builtin's type with or without `<stdio.h>`; Clang 23 declares
/// `fprintf`, `vfprintf` and `fwrite` implicitly only once `FILE` is
/// declared (`-Wbuiltin-requires-header`) and does not know `fputs`,
/// `fputc`, `putc`, `imaxabs` or the `_unlocked` functions at all, so those
/// are `int ()` there. The `_unlocked` functions are GNU-mode names.
#[test]
fn stream_library_functions_are_declared_as_each_compiler_declares_them() {
    const CALLS: &str = "void f(void *s, __builtin_va_list l) { fprintf(s, \"x\"); vfprintf(s, \
                         \"x\", l); fwrite(\"x\", 1, 1, s); fputs(\"x\", s); fputc(1, s); putc(1, \
                         s); imaxabs(-1); fputs_unlocked(\"x\", s); printf_unlocked(\"x\"); }";
    let gcc = [
        "int (void *, const char *, ...)",
        "int (void *, const char *, va_list)",
        "unsigned long (const void *, unsigned long, unsigned long, void *)",
        "int (const char *, void *)",
        "int (int, void *)",
        "int (int, void *)",
        "long (long)",
        "int (const char *, void *)",
        "int (const char *, ...)",
    ];
    let (types, plain, others) =
        implicit_declarations(CALLS, identity(CompilerIdentity::Gcc, CStandard::C17, true));
    assert_eq!((types, plain), (gcc.join("|") + "|", 0));
    // GCC also warns that `fprintf`, `fwrite`, `imaxabs` and
    // `printf_unlocked` are not `int ()` (`-Wbuiltin-declaration-mismatch`).
    assert_eq!(others, [SemanticErrorKind::IncompatibleImplicitBuiltin; 4]);
    // `-std=c17`: the `_unlocked` functions are the program's names.
    let (types, plain, _) = implicit_declarations(
        CALLS,
        identity(CompilerIdentity::Gcc, CStandard::C17, false),
    );
    assert_eq!((types, plain), (gcc[..7].join("|") + "|", 2));
    // Clang without `FILE`: nothing is a library function.
    let (types, plain, _) = implicit_declarations(
        CALLS,
        identity(CompilerIdentity::Clang, CStandard::C17, true),
    );
    assert_eq!((types.as_str(), plain), ("", 9));
    // Clang with `FILE`: the three it knows.
    let declared = format!(
        "typedef struct _IO_FILE FILE; {}",
        CALLS.replace("void *s", "FILE *s")
    );
    let (types, plain, others) = implicit_declarations(
        &declared,
        identity(CompilerIdentity::Clang, CStandard::C17, true),
    );
    assert_eq!(
        (types.as_str(), plain),
        (
            "int (FILE *, const char *, ...)|int (FILE *, const char *, va_list)|unsigned long \
             (const void *, unsigned long, unsigned long, FILE *)|",
            6
        )
    );
    assert_eq!(others, []);
    // `-ffreestanding`: no ordinary name is a builtin.
    for compiler in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        let (types, plain, _) = implicit_declarations(
            CALLS,
            identity(compiler, CStandard::C17, true).with_hosted(false),
        );
        assert_eq!((types.as_str(), plain), ("", 9), "{compiler:?}");
    }
}

/// The reserved aliases: both compilers have `__builtin_fprintf` and the
/// `v*printf` family; `__builtin_fputs`, `__builtin_fputc`,
/// `__builtin_putc`, `__builtin_fwrite`, `__builtin_imaxabs` and the
/// `_unlocked` forms are GCC's alone, which Clang rejects as unknown
/// builtins. Clang needs `FILE` for a stream
/// parameter; GCC's is a `void *`, so any object pointer converts and an
/// integer does not.
#[test]
fn stream_builtin_aliases_follow_each_compilers_tables() {
    const COMMON: &str = "void f(char *b, __builtin_va_list l) { __builtin_vprintf(\"x\", l); \
                          __builtin_vsprintf(b, \"x\", l); __builtin_vsnprintf(b, 2, \"x\", l); }";
    const STREAMS: &str = "void f(void *s, __builtin_va_list l) { __builtin_fprintf(s, \"x\"); \
                           __builtin_vfprintf(s, \"x\", l); }";
    const GCC: &str = "void f(void *s) { __builtin_fputs(\"x\", s); __builtin_fputc(1, s); \
                       __builtin_putc(1, s); __builtin_fwrite(\"x\", 1, 1, s); \
                       __builtin_fputs_unlocked(\"x\", s); __builtin_fputc_unlocked(1, s); \
                       __builtin_putc_unlocked(1, s); __builtin_fwrite_unlocked(\"x\", 1, 1, s); \
                       __builtin_putchar_unlocked(1); __builtin_puts_unlocked(\"x\"); \
                       __builtin_printf_unlocked(\"x\"); __builtin_fprintf_unlocked(s, \"x\"); \
                       (void)__builtin_imaxabs(-1); }";
    let errors = |source: &str, compiler: CompilerIdentity, hosted: bool| {
        let (types, plain, others) = implicit_declarations(
            source,
            identity(compiler, CStandard::C17, true).with_hosted(hosted),
        );
        assert_eq!((types.as_str(), plain), ("", 0), "{source}");
        others
    };
    // Reserved names stay builtins under `-ffreestanding`.
    for hosted in [false, true] {
        for compiler in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
            assert_eq!(errors(COMMON, compiler, hosted), [], "{compiler:?}");
        }
        assert_eq!(errors(STREAMS, CompilerIdentity::Gcc, hosted), []);
        assert_eq!(errors(GCC, CompilerIdentity::Gcc, hosted), []);
        assert_eq!(
            errors(STREAMS, CompilerIdentity::Clang, hosted),
            [SemanticErrorKind::BuiltinRequiresHeader; 2]
        );
        let typed = format!(
            "typedef struct _IO_FILE FILE; {}",
            STREAMS.replace("void *s", "FILE *s")
        );
        assert_eq!(errors(&typed, CompilerIdentity::Clang, hosted), []);
        assert_eq!(
            errors(GCC, CompilerIdentity::Clang, hosted),
            [SemanticErrorKind::UndeclaredIdentifier; 13]
        );
    }
    // GCC: `int *` converts to the stream's `void *`; an integer does not.
    assert_eq!(
        errors(
            "void f(int *p, __builtin_va_list l) { __builtin_fprintf(p, \"x\"); \
             __builtin___vfprintf_chk(p, 1, \"x\", l); __builtin___fprintf_chk(p, 1, \"x\"); }",
            CompilerIdentity::Gcc,
            true
        ),
        []
    );
    assert_eq!(
        errors(
            "void f(__builtin_va_list l) { __builtin___vfprintf_chk(1, 1, \"x\", l); \
             __builtin___fprintf_chk(1, 1, \"x\"); __builtin___printf_chk(1, 1); }",
            CompilerIdentity::Gcc,
            true
        ),
        [SemanticErrorKind::PointerConstraint(crate::configuration::DiagnosticGroup::IntConversion);
            3]
    );
    assert_eq!(
        errors(
            "void f(void) { __builtin_fputs(\"x\", 5); }",
            CompilerIdentity::Gcc,
            true
        ),
        [SemanticErrorKind::PointerConstraint(
            crate::configuration::DiagnosticGroup::IntConversion
        )]
    );
}

/// How many errors, warnings excluded, `source` has.
fn error_count(source: &str, configuration: CompilerConfiguration) -> usize {
    let mut count = 0;
    with_configuration(source, configuration, |context, unit| {
        drop(context.take_pending_errors());
        count = unit.errors;
    });
    count
}

/// A declaration after a call that declared a library builtin implicitly
/// replaces the builtin: GCC 14 accepts `<stdio.h>`'s `FILE *` after its
/// own `void *` silently and a declaration of another type with
/// `-Wbuiltin-declaration-mismatch`; Clang 23 the latter with
/// `-Wincompatible-library-redeclaration`. An implicit `int ()` still
/// conflicts with a later incompatible declaration.
#[test]
fn a_later_declaration_replaces_an_implicitly_declared_builtin() {
    const HEADER: &str = "int print(void *p) { return fputs(\"x\", p) + fputc('x', p) + \
                          fprintf(p, \"x\") + (int)fwrite(\"x\", 1, 1, p); } typedef struct \
                          _IO_FILE FILE; extern int fputs(const char *, FILE *); extern int \
                          fputc(int, FILE *); extern int fprintf(FILE *, const char *, ...); \
                          extern __SIZE_TYPE__ fwrite(const void *, __SIZE_TYPE__, __SIZE_TYPE__, \
                          FILE *); int again(FILE *f) { return fputs(\"x\", f); }";
    const OTHER: &str = "int f(void) { return (int)strlen(\"x\"); } int strlen(int); int g(void) \
                         { return strlen(1); }";
    const STREAM: &str = "typedef struct X FILE; int f(FILE *p) { return fprintf(p, \"x\"); } \
                          struct Y; int fprintf(struct Y *, const char *, ...);";
    for compiler in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        // An implicit declaration is an error from C99 on.
        for gnu in [false, true] {
            let configuration = identity(compiler, CStandard::C89, gnu);
            for source in [HEADER, OTHER, STREAM] {
                assert_eq!(
                    error_count(source, configuration),
                    0,
                    "{compiler:?} {gnu}: {source}"
                );
            }
        }
        assert_eq!(
            error_count(
                "int f(void) { return mine(1); } double mine(int);",
                identity(compiler, CStandard::C89, true)
            ),
            1,
            "{compiler:?}"
        );
    }
}

/// GCC 14 declares an undeclared library builtin whose type is compatible
/// with `int ()` as `int ()` (`implicitly_declare`), so a call of any
/// arguments passes them promoted and only warns where they miss the
/// builtin's (`-Wbuiltin-declaration-mismatch`), and a later definition of
/// another type is the program's function. Clang 23 declares the builtin's
/// prototype and rejects the call; GCC keeps the prototype of a builtin
/// that is not compatible, such as the variadic `fprintf`.
#[test]
fn gcc_calls_a_compatible_implicit_builtin_without_its_prototype() {
    const ARITY: &str = "int odd(void) { return fputs(1, 2, 3) + putc(1.5) + abs(); } int \
                         fputs(int a, int b, int c) { return a + b + c; }";
    const VARIADIC: &str = "int odd(void) { return fprintf(); }";
    for gnu in [false, true] {
        let gcc = identity(CompilerIdentity::Gcc, CStandard::C89, gnu);
        let clang = identity(CompilerIdentity::Clang, CStandard::C89, gnu);
        assert_eq!(error_count(ARITY, gcc), 0, "{gnu}");
        assert!(error_count(ARITY, clang) > 0, "{gnu}");
        assert_eq!(error_count(VARIADIC, gcc), 1, "{gnu}");
    }
}

/// GCC 14 takes an ordinary name for a library builtin in a strict ISO mode
/// only from the revision that has the function (`DEF_C99_BUILTIN` and its
/// kin in `builtins.def`): under `-std=c89`, `imaxabs`, `vsnprintf`,
/// `snprintf`, `llabs` and `sinf` are the program's own, as
/// `aligned_alloc` is in every strict mode before C11 and `strdup` before
/// C23. A GNU mode has them all, and Clang 23 has them in every mode.
/// The `__builtin_` aliases do not depend on the mode.
#[test]
fn strict_modes_leave_later_library_names_to_the_program() {
    const OWN: &str = "int f(void) { return imaxabs(1, 2) + vsnprintf(3) + snprintf(4) + llabs(5, \
                       6) + sinf(7, 8); } int imaxabs(int x, int y) { return x + y; } int \
                       vsnprintf(int x) { return x; } int snprintf(int x) { return x; } int \
                       llabs(int x, int y) { return x + y; } int sinf(int x, int y) { return x + \
                       y; }";
    const ALIASES: &str = "long f(char *b, __builtin_va_list l) { return __builtin_imaxabs(-1) + \
                           __builtin_vsnprintf(b, 2, \"x\", l) + __builtin_llabs(-1); }";
    let gcc = |standard, gnu| identity(CompilerIdentity::Gcc, standard, gnu);
    assert_eq!(error_count(OWN, gcc(CStandard::C89, false)), 0);
    assert_eq!(error_count(OWN, gcc(CStandard::C95, false)), 0);
    assert_ne!(error_count(OWN, gcc(CStandard::C99, false)), 0);
    assert_ne!(error_count(OWN, gcc(CStandard::C89, true)), 0);
    assert_ne!(
        error_count(
            OWN,
            identity(CompilerIdentity::Clang, CStandard::C89, false)
        ),
        0
    );
    for standard in [CStandard::C89, CStandard::C17] {
        assert_eq!(error_count(ALIASES, gcc(standard, false)), 0);
    }
    // An implicit declaration is an error from C99 on, so the later
    // revisions show in the table alone.
    for (name, revision) in [
        ("fputs", Some(CStandard::C89)),
        ("vsprintf", Some(CStandard::C89)),
        ("imaxabs", Some(CStandard::C99)),
        ("vsnprintf", Some(CStandard::C99)),
        ("sinf", Some(CStandard::C99)),
        ("aligned_alloc", Some(CStandard::C11)),
        ("strdup", Some(CStandard::C23)),
        ("roundeven", Some(CStandard::C23)),
        ("fputs_unlocked", None),
        ("stpcpy", None),
        ("nanf32", None),
    ] {
        assert_eq!(crate::builtins::strict_revision(name), revision, "{name}");
    }
}

/// GCC checks the format of `printf_unlocked` and `fprintf_unlocked` only
/// where the name is its builtin: in a GNU mode, through a declaration
/// whose type the builtin's matches. `-std=c17` and a `double` result
/// leave the program's own function unchecked, as GCC 14 does.
#[test]
fn unlocked_formats_are_checked_only_where_the_name_is_a_builtin() {
    const OWN: &str = "int printf_unlocked(const char *s, ...) { return s[0]; } int g(void) { \
                       return printf_unlocked(\"%d\", \"x\"); }";
    const DOUBLE: &str = "double printf_unlocked(const char *s, ...) { return s[0]; } int g(void) \
                          { return printf_unlocked(\"%d\", \"x\"); }";
    const STREAM: &str = "int fprintf_unlocked(void *f, const char *s, ...); int g(void *f) { \
                          return fprintf_unlocked(f, \"%d\", \"x\"); }";
    let formats = |source: &str, gnu: bool| {
        let mut count = 0;
        with_configuration(
            source,
            // GCC checks formats under `-Wformat`, which `-Wall` holds.
            identity(CompilerIdentity::Gcc, CStandard::C17, gnu).with_warning_option(
                crate::configuration::DiagnosticGroup::Format,
                crate::configuration::WarningOption::Enable(true),
            ),
            |context, _| {
                count = context
                    .take_pending_errors()
                    .iter()
                    .filter(|error| {
                        matches!(
                            error,
                            TranslationError::Semantic(SemanticError {
                                kind: SemanticErrorKind::Format(..),
                                ..
                            })
                        )
                    })
                    .count();
            },
        );
        count
    };
    assert_eq!(formats(OWN, true), 1);
    assert_eq!(formats(STREAM, true), 1);
    assert_eq!(formats(OWN, false), 0);
    assert_eq!(formats(STREAM, false), 0);
    assert_eq!(formats(DOUBLE, true), 0);
    assert_eq!(
        formats(
            "double printf(const char *s, ...); int g(void) { return printf(\"%d\", \"x\"); }",
            true
        ),
        0
    );
}

/// `__builtin_abs`, `__builtin_labs`, `__builtin_llabs` and
/// `__builtin_imaxabs` of a constant fold, as in GCC 14 and Clang 23, so
/// the call initializes a static object and is an integer constant
/// expression. The most negative value overflows: GCC folds it to itself
/// outside integer constant expressions and Clang does not fold it.
#[test]
fn absolute_value_builtins_fold_constants() {
    const FOLDS: &str =
        "static int a = __builtin_abs(-7); static long b = __builtin_labs(-7); static long long c \
         = __builtin_llabs(-7); _Static_assert(__builtin_abs(-7) == 7 && __builtin_labs(-8L) == 8 \
         && __builtin_llabs(9) == 9, \"folds\"); enum { E = __builtin_labs(-3) }; int \
         array[__builtin_llabs(-3)]; static long from_floating = __builtin_labs(-7.5);";
    const INTMAX: &str =
        "static __INTMAX_TYPE__ x = __builtin_imaxabs(-7); _Static_assert(__builtin_imaxabs(-7) \
         == 7, \"folds\"); \
         _Static_assert(__builtin_types_compatible_p(__typeof__(__builtin_imaxabs(0)), \
         __INTMAX_TYPE__), \"intmax_t\");";
    const MINIMUM: &str = "static int m = __builtin_abs(-__INT_MAX__ - 1);";
    const RUNTIME: &str = "int f(int x) { static int s = __builtin_abs(x); return s; }";
    for target in [
        crate::target::Target::LinuxGnu,
        crate::target::Target::WindowsMsvc,
    ] {
        for compiler in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
            let configuration = identity(compiler, CStandard::C17, true).with_target(target);
            assert_eq!(error_count(FOLDS, configuration), 0, "{compiler:?}");
            assert_eq!(
                error_count(MINIMUM, configuration) == 0,
                compiler == CompilerIdentity::Gcc
            );
            assert_ne!(error_count(RUNTIME, configuration), 0);
        }
        let gcc = identity(CompilerIdentity::Gcc, CStandard::C17, true).with_target(target);
        assert_eq!(error_count(INTMAX, gcc), 0);
    }
}

/// `__builtin_fabs`, `__builtin_fabsf` and `__builtin_fabsl` of a constant
/// fold, as in GCC 14 and Clang 23, so the call initializes a static
/// object, including the binary128 `long double` of WebAssembly; a
/// non-constant operand still does not.
#[test]
fn floating_absolute_value_builtins_fold_constants() {
    const FOLDS: &str = "static double d = __builtin_fabs(-2.0); static float f = \
                         __builtin_fabsf(-1.0f); static long double l = __builtin_fabsl(-3.0L); \
                         static double i = __builtin_fabs(-1); static float n = \
                         __builtin_fabsf(-__builtin_nanf(\"\")); static double z = \
                         __builtin_fabs(-0.0) + __builtin_fabsl(-1e300L);";
    const RUNTIME: &str = "double f(double x) { static double s = __builtin_fabs(x); return s; }";
    for target in [
        crate::target::Target::LinuxGnu,
        crate::target::Target::WindowsMsvc,
        crate::target::Target::Wasm32Unknown,
    ] {
        for compiler in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
            let configuration = identity(compiler, CStandard::C17, true).with_target(target);
            assert_eq!(
                error_count(FOLDS, configuration),
                0,
                "{compiler:?} {target:?}"
            );
            assert_ne!(error_count(RUNTIME, configuration), 0);
        }
    }
}

/// Clang gives a `__builtin_` library alias its builtin function type,
/// which only a call takes ("builtin functions must be directly called");
/// GCC's alias designates the library function and has its address.
#[test]
fn clang_library_aliases_must_be_called_directly() {
    const ADDRESSES: &str =
        "int (*a)(const char *, __builtin_va_list) = __builtin_vprintf; int (*b)(char *, const \
         char *, __builtin_va_list) = __builtin_vsprintf; int (*c)(char *, __SIZE_TYPE__, const \
         char *, __builtin_va_list) = &__builtin_vsnprintf; int (*d)(const char *, ...) = \
         __builtin_printf; void *(*e)(void *, const void *, __SIZE_TYPE__) = __builtin_memcpy;";
    const STREAMS: &str = "typedef struct _IO_FILE FILE; int (*a)(FILE *, const char *, ...) = \
                           __builtin_fprintf; int (*b)(FILE *, const char *, __builtin_va_list) = \
                           __builtin_vfprintf;";
    const CALLS: &str = "int f(const char *s, __builtin_va_list l) { return \
                         (__builtin_vprintf)(s, l) + __builtin_printf(s); }";
    let gcc = identity(CompilerIdentity::Gcc, CStandard::C17, true);
    assert_eq!(error_count(ADDRESSES, gcc), 0);
    assert_eq!(error_count(&STREAMS.replace("FILE *", "void *"), gcc), 0);
    for compiler in [CompilerIdentity::Clang, CompilerIdentity::ClangCl] {
        let clang = identity(compiler, CStandard::C17, true);
        assert_eq!(error_count(ADDRESSES, clang), 5, "{compiler:?}");
        assert_eq!(error_count(STREAMS, clang), 2);
        assert_eq!(error_count(CALLS, clang), 0);
    }
    // A program's declaration of a builtin's reserved name, a library
    // alias or not and in any scope, leaves it Clang's builtin, which still
    // must be called directly; an unknown `__builtin_` name is an ordinary
    // function. GCC accepts each.
    let declared = [
        "int __builtin_vprintf(const char *, __builtin_va_list); void f(void) { \
         (void)&__builtin_vprintf; }",
        "void *__builtin_memcpy(void *, const void *, __SIZE_TYPE__); void f(void) { \
         (void)&__builtin_memcpy; }",
        "int __builtin_printf(const char *, ...); void f(void) { (void)__builtin_printf; }",
        "int __builtin_popcount(unsigned); void f(void) { (void)&__builtin_popcount; }",
        "void __builtin_trap(void); void f(void) { (void)&__builtin_trap; }",
        "int __builtin_abs(int); int (*p)(int) = __builtin_abs;",
        "void f(void) { int __builtin_vprintf(const char *, __builtin_va_list); \
         (void)&__builtin_vprintf; }",
    ];
    let ordinary = [
        "int __builtin_unknown_name(int); void f(void) { (void)&__builtin_unknown_name; }",
        "int __builtin_vprintf(const char *, __builtin_va_list); int f(__builtin_va_list l) { \
         return __builtin_vprintf(\"x\", l); }",
    ];
    for source in declared {
        assert_eq!(error_count(source, gcc), 0, "{source}");
        let clang = identity(CompilerIdentity::Clang, CStandard::C17, true);
        assert_eq!(error_count(source, clang), 1, "{source}");
    }
    for source in ordinary {
        for compiler in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
            let configuration = identity(compiler, CStandard::C17, true);
            assert_eq!(
                error_count(source, configuration),
                0,
                "{compiler:?} {source}"
            );
        }
    }
}

/// Clang types a library builtin's stream parameter with the latest
/// declaration named `FILE` in the translation unit's context when the
/// builtin is first used: a typedef or a structure, union or enumeration
/// tag, declared at file scope, in a file-scope prototype or in a member
/// list; a block-scope one does not count, and a mere reference to a tag
/// declares nothing new. With none, the builtin is unknown (Clang 23).
#[test]
fn clang_takes_the_stream_type_from_the_latest_file_declaration() {
    const CALL: &str = "{ return __builtin_fprintf(p, \"%s\", \"x\"); }";
    let accepted = [
        "struct FILE; int f(struct FILE *p)",
        "struct FILE { int x; }; int f(struct FILE *p)",
        "struct FILE; int f(void *p)",
        "union FILE; int f(union FILE *p)",
        "enum FILE { A }; int f(enum FILE *p)",
        "int f(struct FILE *p)",
        "struct S { struct FILE *q; }; int f(struct FILE *p)",
        "struct FILE *g; int f(struct FILE *p)",
        "struct FILE; typedef int FILE; int f(FILE *p)",
        "typedef int FILE; struct FILE; int f(struct FILE *p)",
        "struct FILE; typedef int FILE; struct FILE *g; int f(FILE *p)",
        "struct FILE; typedef int FILE; struct FILE; int f(struct FILE *p)",
    ];
    let rejected = [
        "struct _IO_FILE; int f(struct _IO_FILE *p)",
        "int f(void *p)",
        "int f(int p)",
        "struct FILE; struct _IO_FILE; int f(struct _IO_FILE *p)",
        "void g(void) { struct FILE; } int f(void *p)",
        "int g(struct FILE *p) { return __builtin_fprintf(p, \"\"); } struct FILE; int f(struct \
         FILE *p)",
    ];
    for compiler in [CompilerIdentity::Clang, CompilerIdentity::ClangCl] {
        let clang = identity(compiler, CStandard::C17, true);
        for declarations in accepted {
            let source = format!("{declarations} {CALL}");
            assert_eq!(error_count(&source, clang), 0, "{compiler:?} {source}");
        }
        for declarations in rejected {
            let source = format!("{declarations} {CALL}");
            assert!(error_count(&source, clang) > 0, "{compiler:?} {source}");
        }
    }
}
