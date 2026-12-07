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
    assert_eq!(others, []);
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
/// `__builtin_putc`, `__builtin_fwrite`, `__builtin_imaxabs`, the
/// `_unlocked` forms and GCC 15's `__builtin_uabs` family are GCC's alone,
/// which Clang rejects as unknown builtins. Clang needs `FILE` for a stream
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
                       (void)(__builtin_imaxabs(-1) + __builtin_uabs(-1) + __builtin_ulabs(-1) + \
                       __builtin_ullabs(-1) + __builtin_uimaxabs(-1)); }";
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
            [SemanticErrorKind::UndeclaredIdentifier; 17]
        );
    }
    // GCC: `int *` converts to the stream's `void *`; an integer does not.
    assert_eq!(
        errors(
            "void f(int *p) { __builtin_fprintf(p, \"x\"); __builtin___fprintf_chk(p, 1, \"x\"); }",
            CompilerIdentity::Gcc,
            true
        ),
        []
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

/// GCC 15's `__builtin_uabs`, `__builtin_ulabs`, `__builtin_ullabs` and
/// `__builtin_uimaxabs` give the magnitude in the unsigned type, the most
/// negative value's too, and fold a constant operand.
#[test]
fn unsigned_absolute_value_builtins_fold_in_the_unsigned_type() {
    let source = "_Static_assert(__builtin_uabs(-2147483647 - 1) == 2147483648u, \"int\");
        _Static_assert(__builtin_uabs(3) == 3 && __builtin_uabs(-3) == 3, \"small\");
        _Static_assert(__builtin_ullabs(-9223372036854775807LL - 1) == 9223372036854775808ULL, \
                  \"long long\");
        _Static_assert(__builtin_uimaxabs(-9223372036854775807LL - 1) == 9223372036854775808ULL, \
                  \"intmax_t\");
        _Static_assert(__builtin_ulabs(-5L) == 5 && __builtin_uabs(-1) > 0, \"unsigned\");
        _Static_assert(__builtin_types_compatible_p(__typeof__(__builtin_uabs(0)), unsigned), \
                  \"unsigned int\");
        _Static_assert(__builtin_types_compatible_p(__typeof__(__builtin_ulabs(0)), unsigned \
                  long), \"unsigned long\");
        _Static_assert(__builtin_types_compatible_p(__typeof__(__builtin_ullabs(0)), unsigned long \
                  long), \"unsigned long long\");
        _Static_assert(__builtin_types_compatible_p(__typeof__(__builtin_uimaxabs(0)), \
                  __UINTMAX_TYPE__), \"uintmax_t\");
        static unsigned stored = __builtin_uabs(-7);";
    for target in [
        crate::target::Target::LinuxGnu,
        crate::target::Target::WindowsGnu,
        crate::target::Target::WindowsMsvc,
    ] {
        with_configuration(
            source,
            identity(CompilerIdentity::Gcc, CStandard::C17, true).with_target(target),
            |context, unit| {
                assert_eq!(
                    unit.errors,
                    0,
                    "{target:?}: {:?}",
                    context.take_pending_errors()
                );
            },
        );
    }
}
