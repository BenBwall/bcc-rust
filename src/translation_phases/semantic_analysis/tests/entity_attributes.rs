//! GNU entity attributes: retained symbol facts, cleanup regions, and the
//! applicability and jump diagnostics Clang gives (bundled Clang 23 on
//! x86_64-unknown-linux-gnu and x86_64-w64-windows-gnu; GCC 15 for the
//! priority range).

use super::*;
use crate::{
    configuration::CompilerConfiguration,
    target::Target,
};

fn gnu(target: Target) -> CompilerConfiguration {
    CompilerConfiguration::default()
        .with_target(target)
        .with_gnu_extensions(true)
}

/// The semantic diagnostic kinds `source` reports, in order.
fn kinds(source: &str, target: Target) -> Vec<SemanticErrorKind> {
    let mut kinds = Vec::new();
    with_configuration(source, gnu(target), |context, _| {
        for error in context.take_pending_errors() {
            if let TranslationError::Semantic(error) = error {
                kinds.push(error.kind);
            }
        }
    });
    kinds
}

fn binding(context: &Context<'_>, s: &SemanticTranslationUnit<'_>, name: &str) -> usize {
    s.bindings
        .iter()
        .rposition(|b| context.string_cache.at(b.name.name) == name)
        .unwrap_or_else(|| panic!("no binding {name}"))
}

#[test]
fn entity_attributes_merge_over_declarations_and_resolve_aliases() {
    let source = r#"
int real(int x) { return x; }
int first(int) __attribute__((alias("second")));
int second(int) __attribute__((alias("real")));
extern int value __attribute__((weak));
__attribute__((section(".data.mine"), used)) int stored = 1;
static int keep __attribute__((used));
__attribute__((visibility("hidden"))) int hidden_object;
__attribute__((visibility("hidden"))) static int internal_object;
__attribute__((aligned(32))) void aligned_function(void) {}
void late(void);
void late(void) __attribute__((weak));
void late(void) {}
"#;
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        with_configuration(source, gnu(target), |context, s| {
            assert_eq!(
                context.error_count(),
                0,
                "{:?}",
                context.take_pending_errors()
            );
            let attributes = |name| s.entity_attributes(binding(context, s, name)).copied();
            assert!(attributes("value").unwrap().weak);
            assert!(attributes("late").unwrap().weak);
            let stored = attributes("stored").unwrap();
            assert_eq!(stored.section, Some(".data.mine"));
            assert!(stored.used && !stored.weak);
            assert!(attributes("keep").unwrap().used);
            assert_eq!(
                attributes("hidden_object").unwrap().visibility,
                Some(Visibility::Hidden)
            );
            // Internal linkage has no symbol visibility; Clang is silent.
            assert!(attributes("internal_object").is_none());
            assert_eq!(attributes("aligned_function").unwrap().code_alignment, 32);
            assert!(attributes("real").is_none());
            // Chains resolve to the final definition.
            assert_eq!(s.symbols.aliases.len(), 2);
            for alias in s.symbols.aliases {
                assert_eq!(
                    context.string_cache.at(s.bindings[alias.target].name.name),
                    "real"
                );
            }
            assert_eq!(s.symbols.refusals, []);
        });
    }
}

#[test]
fn overloaded_aliases_and_alias_chains_keep_each_emitted_entity() {
    for target in [
        Target::LinuxGnu,
        Target::LinuxMusl,
        Target::WindowsGnu,
        Target::WindowsMsvc,
    ] {
        let (integer, real) = if target == Target::WindowsMsvc {
            ("?f@@$$J0YAHH@Z", "?f@@$$J0YANN@Z")
        } else {
            ("_Z1fi", "_Z1fd")
        };
        let source = format!(
            "int ti(int n) {{ return n; }} double td(double n) {{ return n; }} int f(int) \
             __attribute__((overloadable,alias(\"ti\"))); double f(double) \
             __attribute__((overloadable,alias(\"td\"))); int f(int) \
             __attribute__((overloadable)); int through_i(int) \
             __attribute__((alias(\"{integer}\"))); double through_d(double) \
             __attribute__((alias(\"{real}\")));"
        );
        with_configuration(&source, gnu(target), |context, s| {
            assert_eq!(s.errors, 0, "{:?}", context.take_pending_errors());
            let aliases: Vec<_> = s
                .symbols
                .aliases
                .iter()
                .map(|alias| {
                    let name = s
                        .function_extensions
                        .function(alias.binding)
                        .map_or(s.bindings[alias.binding].name.name, |extension| {
                            extension.abi_name
                        });
                    (
                        context.string_cache.at(name),
                        context.string_cache.at(s.bindings[alias.target].name.name),
                    )
                })
                .collect();
            assert_eq!(
                aliases,
                [
                    (integer, "ti"),
                    (real, "td"),
                    ("through_i", "ti"),
                    ("through_d", "td")
                ],
                "{target:?}"
            );
        });
    }
}

#[test]
fn aliases_require_the_targets_emitted_abi_name_and_a_definition() {
    use SemanticErrorKind as K;
    for target in [
        Target::LinuxGnu,
        Target::LinuxMusl,
        Target::WindowsGnu,
        Target::WindowsMsvc,
    ] {
        let microsoft = target == Target::WindowsMsvc;
        for name in ["f", "_Z1fi", "?f@@$$J0YAHH@Z"] {
            let valid = name == if microsoft { "?f@@$$J0YAHH@Z" } else { "_Z1fi" };
            let source = format!(
                "int f(int n) __attribute__((overloadable)) {{ return n; }} int a(int) \
                 __attribute__((alias(\"{name}\")));"
            );
            assert_eq!(
                kinds(&source, target),
                if valid {
                    &[][..]
                } else {
                    &[K::AliasTarget][..]
                },
                "{target:?} {source}"
            );
        }
        let name = if microsoft { "?f@@$$J0YAHH@Z" } else { "_Z1fi" };
        for (definition, parameter, expected) in [
            (";", "int", K::AliasTarget),
            ("{ return n; }", "double", K::AliasTypeMismatch),
        ] {
            let source = format!(
                "int f(int n) __attribute__((overloadable)) {definition} int a({parameter}) \
                 __attribute__((alias(\"{name}\")));"
            );
            assert_eq!(kinds(&source, target), [expected], "{target:?} {source}");
        }
        let source = "int f(int n) __attribute__((overloadable)) {return n;} int t(int n) {return \
                      n;} int f(int) __attribute__((overloadable,alias(\"t\")));";
        assert_eq!(kinds(source, target), [K::AliasDefinition], "{target:?}");
    }
}

#[test]
fn block_aliases_validate_arguments_but_remain_ordinary_declarations() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        let source = "int use(void) { int f(void) __attribute__((alias(\"missing\"))); extern int \
                      object __attribute__((alias(\"absent\"))); return f()+object; }";
        with_configuration(source, gnu(target), |context, s| {
            assert_eq!(s.errors, 0, "{:?}", context.take_pending_errors());
            assert!(s.symbols.aliases.is_empty());
        });
        for source in [
            "int use(void) { int f(void) __attribute__((alias())); return 0; }",
            "int use(void) { extern int object __attribute__((alias(2))); return 0; }",
        ] {
            assert_eq!(
                kinds(source, target),
                [SemanticErrorKind::AttributeArguments],
                "{source}"
            );
        }
        for (first, second) in [
            (
                "int a(void) __attribute__((alias(\"target\")));",
                "int a(void) __attribute__((alias(\"target\")));",
            ),
            (
                "int owner(void) {int a(void) __attribute__((alias(\"target\")));return 0;}",
                "int a(void) __attribute__((alias(\"target\")));",
            ),
            (
                "int a(void) __attribute__((alias(\"target\")));",
                "int owner(void) {int a(void) __attribute__((alias(\"target\")));return 0;}",
            ),
        ] {
            let source = format!("int target(void) {{return 1;}} {first} {second}");
            assert_eq!(
                kinds(&source, target),
                [SemanticErrorKind::DuplicateDefinition],
                "{source}"
            );
        }
        let source = "int owner(void) {int a(void) __attribute__((alias(\"missing\")));return 0;} \
                      int a(void){return 2;}";
        assert_eq!(kinds(source, target), [SemanticErrorKind::AliasDefinition]);
    }
}

#[test]
fn alias_abi_names_preserve_definition_and_deferred_body_order() {
    for target in [Target::LinuxGnu, Target::LinuxMusl, Target::WindowsGnu] {
        for (prefix, name) in [
            (
                "void unused(struct {}*) __attribute__((overloadable));",
                "_ZL1gP3$_0",
            ),
            (
                "static int unused(struct {}*p) __attribute__((overloadable)){return 0;}",
                "_ZL1gP3$_1",
            ),
        ] {
            let source = format!(
                "{prefix} static int g(struct {{}}*p) __attribute__((overloadable)){{return 7;}} \
                 __typeof__(g) exposed __attribute__((alias(\"{name}\")));"
            );
            with_configuration(&source, gnu(target), |context, s| {
                assert_eq!(s.errors, 0, "{:?}", context.take_pending_errors());
                assert_eq!(s.symbols.aliases.len(), 1);
                let extension = s
                    .function_extensions
                    .function(s.symbols.aliases[0].target)
                    .unwrap();
                assert_eq!(context.string_cache.at(extension.abi_name), name);
            });
        }
        let declarations = "struct {int x;} a; struct {int x;} b; int takea(__typeof__(a)) \
                            __attribute__((overloadable));";
        let deferred =
            "static int other(__typeof__(b) q) __attribute__((overloadable)){return q.x;}";
        let eager = "int eager(void){return takea(a);}";
        let aliased = "static int helper(void){return takea(a);} int exposed(void) \
                       __attribute__((alias(\"helper\")));";
        for (body, ordinal) in [
            (format!("{deferred} {eager}"), 1),
            (format!("{eager} {deferred}"), 0),
            (format!("{aliased} {deferred}"), 1),
            (format!("{aliased} {eager} {deferred}"), 0),
            (format!("{aliased} {deferred} {eager}"), 1),
        ] {
            let source = format!("{declarations} {body}");
            with_configuration(&source, gnu(target), |context, s| {
                assert_eq!(s.errors, 0, "{:?}", context.take_pending_errors());
                let extension = s
                    .function_extensions
                    .function(binding(context, s, "takea"))
                    .unwrap();
                assert_eq!(
                    context.string_cache.at(extension.abi_name),
                    format!("_Z5takea3$_{ordinal}"),
                    "{source}"
                );
            });
        }
        let declarations = "struct {int x;} a; struct {int x;} b; int takea(__typeof__(a)) \
                            __attribute__((overloadable)); int takeb(__typeof__(b)) \
                            __attribute__((overloadable)); static int h(void){return takea(a);} \
                            static int i(void){return takeb(b);}";
        let alias = "int exposed(void) __attribute__((alias(\"h\")));";
        let eager = "int eager(void){return i();}";
        for (suffix, first) in [
            (format!("{alias} {eager}"), "takea"),
            (format!("{eager} {alias}"), "takeb"),
        ] {
            let source = format!("{declarations} {suffix}");
            with_configuration(&source, gnu(target), |context, s| {
                assert_eq!(s.errors, 0, "{:?}", context.take_pending_errors());
                for name in ["takea", "takeb"] {
                    let extension = s
                        .function_extensions
                        .function(binding(context, s, name))
                        .unwrap();
                    assert_eq!(
                        context.string_cache.at(extension.abi_name),
                        format!("_Z5{name}3$_{}", usize::from(name != first)),
                        "{source}"
                    );
                }
            });
        }
    }
}

#[test]
fn returns_twice_is_one_retained_fact_for_attributes_and_cataloged_names() {
    let source = r"
typedef long jmp_buf[25];
int _setjmp(jmp_buf);
int __sigsetjmp(jmp_buf, int);
void longjmp(jmp_buf, int);
__attribute__((returns_twice)) int save(void *);
int plain(void *);
static int vfork(void) { return 0; }
";
    with_configuration(source, gnu(Target::LinuxGnu), |context, s| {
        assert_eq!(
            context.error_count(),
            0,
            "{:?}",
            context.take_pending_errors()
        );
        let returns_twice = |name| {
            s.entity_attributes(binding(context, s, name))
                .is_some_and(|attributes| attributes.returns_twice)
        };
        for name in ["_setjmp", "__sigsetjmp", "save"] {
            assert!(returns_twice(name), "{name}");
        }
        // `longjmp` restores rather than returns twice; an internal
        // function is not the library's.
        for name in ["longjmp", "plain", "vfork"] {
            assert!(!returns_twice(name), "{name}");
        }
    });
}

#[test]
fn constructors_and_destructors_register_definitions_in_order() {
    let source = r"
__attribute__((constructor(300))) static void a(void) {}
void b(void) __attribute__((destructor));
__attribute__((constructor, destructor(200))) void c(void) {}
void b(void) {}
__attribute__((constructor)) void declared_only(void);
__attribute__((constructor(1 + 200))) void d() {}
";
    with_configuration(source, gnu(Target::LinuxGnu), |context, s| {
        assert_eq!(
            context.error_count(),
            0,
            "{:?}",
            context.take_pending_errors()
        );
        let registered: Vec<_> = s
            .symbols
            .init_functions
            .iter()
            .map(|init| {
                (
                    context.string_cache.at(s.bindings[init.binding].name.name),
                    init.kind,
                    init.priority,
                )
            })
            .collect();
        assert_eq!(
            registered,
            [
                ("a", InitFunctionKind::Constructor, 300),
                ("c", InitFunctionKind::Constructor, 65_535),
                ("c", InitFunctionKind::Destructor, 200),
                ("b", InitFunctionKind::Destructor, 65_535),
                ("d", InitFunctionKind::Constructor, 201),
            ]
        );
    });
}

#[test]
fn cleanup_regions_follow_declarations_and_their_initializers() {
    let source = r"
void drop(int *p);
void release(void *p);
int value(void);
void f(void) {
    int a __attribute__((cleanup(drop))) = value();
    {
        long b __attribute__((cleanup(release)));
        int c __attribute__((cleanup(drop))) = a;
    }
}
";
    with_configuration(source, gnu(Target::LinuxGnu), |context, s| {
        assert_eq!(
            context.error_count(),
            0,
            "{:?}",
            context.take_pending_errors()
        );
        let calls: Vec<_> = s
            .control
            .regions
            .iter()
            .filter_map(|region| match (region.kind, region.cleanup) {
                | (
                    RegionKind::CleanupDeclaration(variable),
                    CleanupKind::Call {
                        variable: called,
                        function,
                    },
                ) => {
                    assert_eq!(variable, called);
                    Some((
                        context.string_cache.at(s.bindings[variable.0].name.name),
                        context.string_cache.at(s.bindings[function.0].name.name),
                    ))
                },
                | _ => None,
            })
            .collect();
        assert_eq!(calls, [("a", "drop"), ("b", "release"), ("c", "drop")]);
        // `c`'s region is inside `b`'s: its cleanup link reaches `b`'s.
        let c = s
            .control
            .regions
            .iter()
            .position(|region| {
                matches!(region.kind, RegionKind::CleanupDeclaration(v) if context.string_cache.at(s.bindings[v.0].name.name) == "c")
            })
            .unwrap();
        let parent = s.control.regions[c].parent.unwrap();
        let outer = s.control.regions[parent.0].nearest_cleanup.unwrap();
        assert!(matches!(
            s.control.regions[outer.0].kind,
            RegionKind::CleanupDeclaration(v) if context.string_cache.at(s.bindings[v.0].name.name) == "b"
        ));
        // The initializer `value()` executes before `a`'s region opens.
        let call = s
            .expressions
            .iter()
            .find(|info| matches!(info.expression.kind, ExpressionType::Call { .. }))
            .unwrap();
        let point = s.control.expression_point(call.expression).unwrap();
        assert!(s.control.regions[point.region.0].nearest_cleanup.is_none());
    });
}

#[test]
fn attribute_diagnostics_match_clang() {
    use SemanticErrorKind as K;
    let cases: &[(&str, &[SemanticErrorKind])] = &[
        ("__attribute__((frobnicate)) int x;", &[K::UnknownAttribute]),
        ("[[vendor::frobnicate]] int x;", &[K::UnknownAttribute]),
        // GCC-only, unknown to bundled Clang, which ignores either order.
        (
            "struct __attribute__((scalar_storage_order(\"big-endian\"))) S { int a; };",
            &[K::UnknownAttribute],
        ),
        ("static int x __attribute__((weak));", &[K::WeakInternal]),
        (
            "void f(void) { int x __attribute__((weak)); }",
            &[K::WeakInternal],
        ),
        (
            "typedef int T __attribute__((weak));",
            &[K::IgnoredAttribute],
        ),
        ("int x __attribute__((weak(1)));", &[K::AttributeArguments]),
        (
            "int t = 1; int a __attribute__((alias(\"t\")));",
            &[K::AliasDefinition],
        ),
        (
            "extern int a __attribute__((alias(\"missing\")));",
            &[K::AliasTarget],
        ),
        (
            "extern int d; extern int a __attribute__((alias(\"d\")));",
            &[K::AliasTarget],
        ),
        (
            "void f(void) {} extern int a __attribute__((alias(\"f\")));",
            &[K::AliasKind],
        ),
        (
            "extern int a __attribute__((alias(\"b\"))); extern int b \
             __attribute__((alias(\"a\")));",
            &[K::AliasCycle, K::AliasCycle],
        ),
        (
            "void f(void) {} void a(int) __attribute__((alias(\"f\")));",
            &[K::AliasTypeMismatch],
        ),
        (
            "extern int a __attribute__((alias(t)));",
            &[K::AttributeArguments],
        ),
        (
            "void f(void) { int x __attribute__((alias(\"f\"))); }",
            &[K::AttributeSubject],
        ),
        (
            "void f(void) { int x __attribute__((section(\"s\"))); }",
            &[K::AttributeSubject],
        ),
        (
            "void f(void) { int x __attribute__((used)); }",
            &[K::IgnoredAttribute],
        ),
        (
            "void f(void) __attribute__((section(\"a\"))); void f(void) \
             __attribute__((section(\"b\")));",
            &[K::SectionMismatch],
        ),
        (
            "int x __attribute__((visibility(\"bogus\")));",
            &[K::InvalidVisibility],
        ),
        (
            "__attribute__((constructor(50))) void f(void) {}",
            &[K::ReservedPriority],
        ),
        (
            "__attribute__((constructor(65536))) void f(void) {}",
            &[K::InvalidPriority],
        ),
        (
            "__attribute__((destructor(-1))) void f(void) {}",
            &[K::InvalidPriority],
        ),
        (
            "__attribute__((constructor(\"x\"))) void f(void) {}",
            &[K::AttributeRequiresConstant],
        ),
        (
            "__attribute__((constructor)) int x;",
            &[K::IgnoredAttribute],
        ),
        (
            "void d(int *); int x __attribute__((cleanup(d)));",
            &[K::IgnoredAttribute],
        ),
        (
            "void d(int *); void f(void) { static int x __attribute__((cleanup(d))); }",
            &[K::IgnoredAttribute],
        ),
        (
            "void d(int *); void f(int p __attribute__((cleanup(d)))) {}",
            &[K::IgnoredAttribute],
        ),
        (
            "void f(void) { int x __attribute__((cleanup(nope))); }",
            &[K::UndeclaredIdentifier],
        ),
        (
            "int o; void f(void) { int x __attribute__((cleanup(o))); }",
            &[K::CleanupNotFunction],
        ),
        (
            "void f(void) { int x __attribute__((cleanup(\"f\"))); }",
            &[K::CleanupNotFunction],
        ),
        (
            "void d(int *, int); void f(void) { int x __attribute__((cleanup(d))); }",
            &[K::CleanupParameterCount],
        ),
        (
            "void d(); void f(void) { int x __attribute__((cleanup(d))); }",
            &[K::CleanupParameterCount],
        ),
        (
            "void d(unsigned *); void f(void) { int x __attribute__((cleanup(d))); }",
            &[K::CleanupParameterType],
        ),
        (
            "void d(int *); void f(void) { int x __attribute__((cleanup(d, d))); }",
            &[K::AttributeArguments],
        ),
        (
            "void d(int *); void f(void) { goto in; { int x __attribute__((cleanup(d))) = 1; in:; \
             } }",
            &[K::JumpIntoCleanupScope],
        ),
        (
            "void d(int *); void f(int n) { switch (n) { int x __attribute__((cleanup(d))); case \
             1:; } }",
            &[K::SwitchIntoCleanupScope],
        ),
        (
            "void d(int *); void f(void) { void *t = &&out; { int x __attribute__((cleanup(d))) = \
             1; goto *t; } out:; }",
            &[K::IndirectJumpCleanupScope],
        ),
        // Clang's jump checker: a computed goto may neither enter nor leave
        // a cleanup scope, whichever address-taken label it reaches.
        (
            "void d(int *); void f(void *t) { goto *t; { int x __attribute__((cleanup(d))) = 1; \
             in:; } void *p = &&in; }",
            &[K::IndirectJumpCleanupScope],
        ),
        (
            "void d(int *); void f(void) { { void *t = &&l; l:; int x __attribute__((cleanup(d))) \
             = 1; goto *t; } }",
            &[K::IndirectJumpCleanupScope],
        ),
        (
            "void d(int *); void f(void) { { int x __attribute__((cleanup(d))) = 1; void *t = \
             &&m; { int y __attribute__((cleanup(d))) = 2; goto *t; } m:; } }",
            &[K::IndirectJumpCleanupScope],
        ),
        (
            "void stdcall_f(void) __attribute__((stdcall));",
            &[K::IgnoredConvention],
        ),
        // Clang gives GCC's attributes a `gnu::` scope and its own a
        // `clang::` scope; the other scope is unknown and has no effect.
        (
            "[[clang::constructor]] void f(void) {}",
            &[K::UnknownAttribute],
        ),
        ("[[clang::weak]] extern int w;", &[K::UnknownAttribute]),
        ("[[gnu::overloadable]] void f(int);", &[K::UnknownAttribute]),
        // Names only some targets know.
        (
            "__attribute__((dllimport)) extern int i;",
            &[K::UnknownAttribute],
        ),
        // Clang's attributes beyond bcc's own rules are known.
        (
            "__attribute__((guarded_var)) int g; __attribute__((noderef)) int *p;",
            &[],
        ),
        // An attribute a redeclaration adds after the definition is
        // ignored; one already written before the definition is not.
        (
            "int f(void) { return 0; } int f(void) __attribute__((weak, cold));",
            &[K::AttributeAfterDefinition, K::AttributeAfterDefinition],
        ),
        (
            "__attribute__((used)) int f(void); int f(void) { return 0; } int f(void) \
             __attribute__((used, noreturn, cdecl));",
            &[],
        ),
        (
            "int o = 1; extern int o __attribute__((section(\"s\")));",
            &[K::AttributeAfterDefinition],
        ),
        // A tentative definition completes at the end of the unit.
        (
            "int t; int t __attribute__((section(\"s\"))); int t = 2;",
            &[],
        ),
        // Argument errors rather than parse errors, as Clang reports them.
        ("__attribute__((constructor())) void f(void) {}", &[]),
        (
            "__attribute__((constructor(1, 2))) void f(void) {}",
            &[K::AttributeArguments],
        ),
        (
            "__attribute__((destructor(200, x))) void f(void) {}",
            &[K::AttributeArguments],
        ),
        // The undeclared identifier is the only error.
        (
            "__attribute__((constructor(missing))) void f(void) {}",
            &[K::UndeclaredOutsideFunction],
        ),
        (
            "void f(void) __attribute__((section(L\"x\")));",
            &[K::UnevaluatedStringPrefix],
        ),
        (
            "typedef int T __attribute__((section(\"s\")));",
            &[K::AttributeSubject],
        ),
        (
            "void f(void) {} typedef int T __attribute__((alias(\"f\")));",
            &[K::AttributeSubject],
        ),
        (
            "struct S { int m __attribute__((section(\"s\"))); };",
            &[K::AttributeSubject],
        ),
        (
            "void f(void) {} struct S { int m __attribute__((alias(\"f\"))); };",
            &[K::AttributeSubject],
        ),
        (
            "void f(int p __attribute__((section(\"s\"))));",
            &[K::AttributeSubject],
        ),
        // Microsoft `selectany` is for data with external linkage.
        (
            "__attribute__((selectany)) int f(void) { return 1; }",
            &[K::SelectAnySubject],
        ),
        (
            "static __attribute__((selectany)) int s = 1;",
            &[K::SelectAnySubject],
        ),
        (
            "void f(void) { __attribute__((selectany)) int l = 1; (void)l; }",
            &[K::SelectAnySubject],
        ),
        ("typedef int T __attribute__((selectany));", &[]),
        // An `extern` `selectany` declaration is a definition.
        (
            "extern int d __attribute__((selectany)); int d = 5;",
            &[K::DuplicateDefinition],
        ),
        (
            "extern int a[] __attribute__((selectany));",
            &[K::IncompleteTentativeDefinition],
        ),
        (
            "extern int e; extern int e __attribute__((selectany)); int f;",
            &[],
        ),
    ];
    for &(source, expected) in cases {
        assert_eq!(kinds(source, Target::LinuxGnu), expected, "{source}");
    }
}

#[test]
fn valid_cleanup_signatures_and_jumps_are_accepted() {
    for source in [
        "void d(void *); void f(void) { volatile int x __attribute__((cleanup(d))); }",
        "void d(int *); void f(void) { const int x __attribute__((cleanup(d))) = 1; }",
        "void d(const int *); void f(void) { int x __attribute__((cleanup(d))); }",
        "int d(int *, ...); void f(void) { int x __attribute__((cleanup(d))); }",
        "void d(void *); void f(int n) { int v[n] __attribute__((cleanup(d))); }",
        "void d(int *); void f(int n) { again:; int x __attribute__((cleanup(d))) = n; if (n--) \
         goto again; }",
        "void d(int *); void f(void) { { int x __attribute__((cleanup(d))); goto out; } out:; }",
        "void d(int *); int f(void) { return ({ int x __attribute__((cleanup(d))) = 3; x; }); }",
        "void d(int *); void f(void) { void *t = &&out; goto *t; out:; { int x \
         __attribute__((cleanup(d))); } }",
        // Every target inside the goto's own cleanup scope, or a cleanup
        // scope elsewhere in the function, as Clang accepts.
        "void d(int *); void f(int i) { { int x __attribute__((cleanup(d))) = 1; void *t[] = \
         {&&a, &&b}; goto *t[i]; a:; b:; } }",
        "void d(int *); void f(int i) { void *t[] = {&&a, &&b}; { int x \
         __attribute__((cleanup(d))) = 1; } goto *t[i]; a:; b:; }",
        // Jumps that stay inside one cleanup scope.
        "void d(int *); void f(int n) { int x __attribute__((cleanup(d))) = n; if (n) goto out; \
         n++; out:; }",
        "void d(int *); void f(int n) { { int x __attribute__((cleanup(d))) = n; back: if (n--) \
         goto back; } }",
        // A goto in the variable's own initializer is in its scope already,
        // as in Clang's jump checker; so is one in an enclosing initializer.
        "void d(int *); void f(int n) { int x __attribute__((cleanup(d))) = ({ if (n) goto in; 1; \
         }); in:; }",
        "void d(int *); void f(int n) { int x __attribute__((cleanup(d))) = ({ int y \
         __attribute__((cleanup(d))) = ({ if (n) goto in; 2; }); y; }); in:; }",
    ] {
        assert_eq!(kinds(source, Target::LinuxGnu), [], "{source}");
    }
    // The own-initializer exception does not cover another scope it enters.
    assert_eq!(
        kinds(
            "void d(int *); void f(int n) { int x __attribute__((cleanup(d))) = ({ if (n) goto \
             in; 1; }); { int y __attribute__((cleanup(d))) = 2; in:; } }",
            Target::LinuxGnu
        ),
        [SemanticErrorKind::JumpIntoCleanupScope]
    );
}

/// Scoped and target-specific spellings take effect exactly where Clang
/// knows them; an attribute written after the definition does not.
#[test]
fn entity_attributes_follow_clang_spellings_and_definition_order() {
    let source = r#"
[[gnu::weak]] extern int scoped;
__attribute__((selectany)) const int chosen = 7;
[[clang::weak]] extern int foreign;
int late(void) { return 0; }
int late(void) __attribute__((weak, section(".late")));
void prefixed(void) __attribute__((section(L"wide")));
"#;
    with_configuration(source, gnu(Target::LinuxGnu), |context, s| {
        let attributes = |name| s.entity_attributes(binding(context, s, name)).copied();
        assert!(attributes("chosen").unwrap().select_any);
        assert!(attributes("scoped").unwrap().weak);
        assert!(attributes("foreign").is_none());
        assert!(attributes("late").is_none());
        assert_eq!(attributes("prefixed").unwrap().section, Some("wide"));
    });
    for (target, known) in [(Target::LinuxGnu, false), (Target::WindowsGnu, true)] {
        assert_eq!(
            kinds("__attribute__((dllexport)) int exported;", target).is_empty(),
            known,
            "{target:?}"
        );
    }
    // Clang knows `ifunc` only for glibc's Linux target.
    assert_eq!(
        kinds(
            "int r(void); int f(void) __attribute__((ifunc(\"r\")));",
            Target::LinuxMusl
        ),
        [SemanticErrorKind::UnknownAttribute]
    );
}

#[test]
fn unimplementable_attributes_and_conventions_are_retained_refusals() {
    let cases: &[(&str, Target, Option<UnsupportedAttribute>)] = &[
        (
            "__attribute__((naked)) void f(void) {}",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::Naked),
        ),
        // An entity fact that lowering projects onto the IR function.
        (
            "__attribute__((returns_twice)) int f(void);",
            Target::LinuxGnu,
            None,
        ),
        (
            "void __attribute__((ms_abi)) f(void);",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::CallingConvention),
        ),
        (
            "void __attribute__((ms_abi)) f(void);",
            Target::WindowsGnu,
            None,
        ),
        // A convention no compiler applies on x86-64 leaves the target's
        // own, as Clang ignores it there.
        (
            "void __attribute__((aarch64_vector_pcs)) f(void);",
            Target::LinuxGnu,
            None,
        ),
        (
            "void __attribute__((pcs(\"aapcs\"))) f(void);",
            Target::WindowsGnu,
            None,
        ),
        // Clang knows no `no_callee_saved_registers` and ignores it, but a
        // call needs it: refused as well as warned of as unknown.
        (
            "void __attribute__((no_callee_saved_registers)) f(void);",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::CallingConvention),
        ),
        (
            "void __attribute__((sysv_abi)) f(void);",
            Target::WindowsGnu,
            Some(UnsupportedAttribute::CallingConvention),
        ),
        (
            "typedef void (__attribute__((vectorcall)) *fp)(void);",
            Target::WindowsGnu,
            Some(UnsupportedAttribute::CallingConvention),
        ),
        (
            "struct __attribute__((gcc_struct)) S { int a : 3; };",
            Target::WindowsGnu,
            None,
        ),
        (
            "struct __attribute__((ms_struct)) S { int a : 3; };",
            Target::WindowsGnu,
            None,
        ),
        (
            "__attribute__((constructor)) void f(int x) {}",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::InitFunctionParameters),
        ),
        (
            "int x __attribute__((section(\"a\\\"b\")));",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::SectionName),
        ),
        // A thread-local alias of a thread-local object is Clang's
        // `thread_local alias`; mixing storage durations names the wrong
        // storage, which Clang emits silently.
        (
            "__thread int x = 1; extern __thread int y __attribute__((alias(\"x\")));",
            Target::LinuxGnu,
            None,
        ),
        (
            "__thread int x = 1; extern int y __attribute__((alias(\"x\")));",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::AliasThreadLocal),
        ),
        (
            "int x = 1; extern _Thread_local int y __attribute__((alias(\"x\")));",
            Target::WindowsGnu,
            Some(UnsupportedAttribute::AliasThreadLocal),
        ),
        // Clang attributes whose ABI, addressing or linkage bcc does not
        // model are refused, not accepted as hints.
        (
            "int use(void *p __attribute__((swift_async_context))) { return p != 0; }",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::SwiftParameter),
        ),
        (
            "__attribute__((internal_linkage)) int value = 7;",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::InternalLinkage),
        ),
        (
            "int __attribute__((address_space(256))) *gs;",
            Target::LinuxGnu,
            Some(UnsupportedAttribute::AddressSpace),
        ),
    ];
    for &(source, target, expected) in cases {
        with_configuration(source, gnu(target), |context, s| {
            assert_eq!(
                context.error_count(),
                0,
                "{source}: {:?}",
                context.take_pending_errors()
            );
            assert_eq!(
                s.symbols.refusals.first().map(|refusal| refusal.capability),
                expected,
                "{source} on {target:?}"
            );
        });
    }
}

#[test]
fn system_and_unknown_free_headers_stay_quiet() {
    // Accepted hints and representation attributes produce no diagnostics.
    let source = r"
__attribute__((noreturn, nothrow, leaf)) void quit(int);
__attribute__((format(printf, 1, 2), nonnull(1))) int say(const char *, ...);
__attribute__((malloc, alloc_size(1), warn_unused_result)) void *grab(unsigned long);
struct __attribute__((packed, aligned(4))) P { char c; int i; };
__attribute__((always_inline, gnu_inline)) extern inline int twice(int x) { return 2 * x; }
[[deprecated, maybe_unused]] static int old;
[[gnu::unused]] static int quiet;
";
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        assert_eq!(kinds(source, target), [], "{target:?}");
    }
}

#[test]
fn bss_function_checks_only_definitions_that_must_be_emitted() {
    for section in [
        ".bss.z",
        ".sbss.z",
        ".tbss.z",
        ".gnu.linkonce.sb.z",
        ".llvm.linkonce.tb.z",
    ] {
        for (declaration, expected) in [
            (
                "extern int f(void) { return 1; }",
                &[SemanticErrorKind::BssFunction][..],
            ),
            (
                "__attribute__((used)) static int f(void) { return 1; }",
                &[SemanticErrorKind::BssFunction][..],
            ),
            ("static int f(void) { return 1; }", &[][..]),
            ("inline int f(void) { return 1; }", &[][..]),
            ("extern int f(void);", &[][..]),
        ] {
            let source = format!("__attribute__((section(\"{section}\"))) {declaration}");
            assert_eq!(kinds(&source, Target::LinuxGnu), expected, "{source}");
        }
    }
}

#[test]
fn bss_initializers_report_every_object_with_source_locations() {
    use std::fmt::Write;

    use SemanticErrorKind as K;
    let sections = [
        ".bss",
        ".bss.z",
        ".sbss",
        ".sbss.z",
        ".tbss",
        ".tbss.z",
        ".gnu.linkonce.b.z",
        ".llvm.linkonce.b.z",
        ".gnu.linkonce.sb.z",
        ".llvm.linkonce.sb.z",
        ".gnu.linkonce.tb.z",
        ".llvm.linkonce.tb.z",
    ];
    let mut source = String::new();
    for (index, section) in sections.iter().enumerate() {
        writeln!(
            source,
            "int a{index} __attribute__((section(\"{section}\"))) = 4;"
        )
        .unwrap();
    }
    for target in [Target::LinuxGnu, Target::LinuxMusl] {
        with_configuration(&source, gnu(target), |context, sema| {
            assert_eq!(sema.errors, sections.len());
            assert!(!sema.lowerable(context));
            let errors: Vec<_> = context
                .take_pending_errors()
                .into_iter()
                .filter_map(|error| {
                    if let TranslationError::Semantic(error) = error {
                        Some(error)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(errors.len(), sections.len());
            for (error, section) in errors.iter().zip(sections) {
                assert_eq!(error.kind, K::BssInitializer);
                assert!(error.source_vectors.length() > 0);
                assert_eq!(context.string_cache.at(error.name.unwrap()), section);
            }
        });
    }
    for (declaration, expected) in [
        ("int a = 4;", Some(K::BssInitializer)),
        ("double a = -0.0;", Some(K::BssInitializer)),
        ("double _Complex a = -0.0;", Some(K::BssInitializer)),
        ("int *a = &other;", Some(K::BssFixups)),
        ("int *a = &other + 1;", Some(K::BssFixups)),
        ("_Bool a = &other;", Some(K::BssInitializer)),
        ("_Bool a = (int *)0;", None),
        ("_Bool a = (int *)1;", Some(K::BssInitializer)),
        ("int a[2] = {[0] = 5, [0] = 0};", None),
        ("int *a[1] = {[0] = &other, [0] = 0};", None),
        ("unsigned char a = 256;", None),
        ("int a = 0.5;", None),
        ("float a = 0x1p-200;", None),
        ("char *a = (char *)0 + 0;", None),
        ("char *a = 0 + (char *)0;", None),
        ("char *a = (char *)0 - 0;", None),
        ("char *a = (char *)4 - 4;", None),
        ("int *a = (int *)4 - 1;", None),
        ("_Bool a = (char *)0 + 0;", None),
        ("char *a = (char *)0 + 1;", Some(K::BssInitializer)),
        ("int *a = &other + 0;", Some(K::BssFixups)),
        ("int *a = 0;", None),
        ("double a = 0.0;", None),
        ("char a[3] = \"hi\";", Some(K::BssInitializer)),
        ("char a[3] = \"\\0\";", None),
        ("int a[8] = {[0 ... 7] = 5, [0 ... 7] = 0};", None),
        (
            "int a[8] = {[0 ... 7] = 0, [3] = 5};",
            Some(K::BssInitializer),
        ),
        ("struct { unsigned a:1, b:1; } a = {.a=2, .b=0};", None),
        (
            "struct { unsigned a:1, b:1; } a = {.a=2, .b=1};",
            Some(K::BssInitializer),
        ),
        ("union { int a; long b; } a = {.a=5, .b=0};", None),
        (
            "struct { int n; int a[]; } a = {0, {5}};",
            Some(K::BssInitializer),
        ),
        ("int a[1000000000] = {0};", None),
    ] {
        let source =
            format!("extern int other; __attribute__((section(\".bss.z\"))) {declaration}");
        let errors: Vec<_> = kinds(&source, Target::LinuxGnu)
            .into_iter()
            .filter(|k| matches!(k, K::BssInitializer | K::BssFixups))
            .collect();
        assert_eq!(errors, expected.into_iter().collect::<Vec<_>>(), "{source}");
    }
    assert_eq!(
        kinds(
            "void f(void) { static int a __attribute__((section(\".bss.z\"))) = 4; }",
            Target::LinuxGnu
        ),
        [K::BssInitializer]
    );
    assert_eq!(
        kinds(
            "static int a __attribute__((used,section(\".bss.z\"))) = 4;",
            Target::LinuxGnu
        ),
        [K::BssInitializer]
    );
    // A prior section declaration is inherited by the initialized definition.
    assert_eq!(
        kinds(
            "extern int a __attribute__((section(\".sbss.z\"))); int a = 4;",
            Target::LinuxGnu
        ),
        [K::BssInitializer]
    );
}

#[test]
fn bss_initializers_scale_with_written_operations_not_range_extent() {
    use super::super::initializers::bss::measured_contents;

    let measure = |initializer: &str, expected: Option<bool>| {
        let source =
            format!("unsigned a[] __attribute__((section(\".bss.a\"))) = {{{initializer}}};");
        let mut measured = None;
        with_configuration(&source, gnu(Target::LinuxGnu), |context, sema| {
            let plan = sema.initializers.plans.values().next().unwrap();
            let arena = Bump::new();
            let (result, steps) = measured_contents(
                context,
                sema,
                plan,
                sema.types.layout(plan.ty).unwrap().size,
                &arena,
            );
            assert_eq!(result, expected);
            assert_eq!(sema.errors, usize::from(expected.is_some()));
            assert!(
                steps <= 256 * plan.operations.len() + 1024,
                "{} operations took {steps} steps",
                plan.operations.len()
            );
            measured = Some((plan.operations.len(), steps));
        });
        measured.unwrap()
    };
    // The old sparse replay took 280 seconds on this ordinary written table.
    let table = "0xffffffffu,".repeat(32_000);
    let (operations, steps) = measure(&table, Some(false));
    assert_eq!(operations, 32_001);
    assert!(
        steps < operations + 512,
        "did not stop at the first surviving leaf: {steps}"
    );
    // A later endpoint replacement must not hide surviving middle elements.
    let table = format!("{table}[0]=0,[31999]=0");
    let _ = measure(&table, Some(false));
    // Range length does not change the retained or executed work.
    for value in ["0xffffffffu", "0"] {
        let expected = (value != "0").then_some(false);
        let small = measure(&format!("[0 ... 7] = {value}"), expected);
        let large = measure(&format!("[0 ... 199999] = {value}"), expected);
        let huge = measure(&format!("[0 ... 1999999999] = {value}"), expected);
        assert_eq!(small.0, large.0);
        assert_eq!(small.0, huge.0);
        assert!(large.1 < small.1 + 256);
        assert!(huge.1 < small.1 + 256);
    }
    let _ = measure("[0 ... 199999] = 0xffffffffu, [0 ... 199999] = 0", None);
    let _ = measure(
        "[0 ... 199999] = 0xffffffffu, [0] = 0, [199999] = 0",
        Some(false),
    );
}

/// `#pragma weak NAME` makes the external entity weak, defined or not
/// (gnulib's `gl_cv_have_weak` links a call of an undefined function only
/// the pragma makes weak). Clang leaves strong a definition it emitted
/// before the pragma; GCC applies the pragma wherever it is. The weak
/// alias form makes a weak alias. Each answer is what `nm` shows for the
/// bundled Clang 23's and GCC 13's objects.
#[test]
fn weak_pragmas_make_their_entities_weak() {
    use crate::configuration::CompilerIdentity::{
        self,
        Clang,
        Gcc,
    };
    let weak = |source: &str, identity: CompilerIdentity, name: &str| {
        let mut answer = None;
        with_configuration(
            source,
            gnu(Target::LinuxGnu).with_compiler_identity(identity),
            |context, s| {
                assert_eq!(
                    context.error_count(),
                    0,
                    "{:?}",
                    context.take_pending_errors()
                );
                answer = Some(
                    s.entity_attributes(binding(context, s, name))
                        .is_some_and(|attributes| attributes.weak),
                );
            },
        );
        answer.unwrap()
    };
    for (source, name, clang, gcc) in [
        (
            "extern void xyzzy ();\n#pragma weak xyzzy\nint main (void) { xyzzy (); return 0; }",
            "xyzzy",
            true,
            true,
        ),
        (
            "void f(void);\n#pragma weak f\nvoid f(void) {}",
            "f",
            true,
            true,
        ),
        ("#pragma weak f\nvoid f(void) {}", "f", true, true),
        ("void f(void) {}\n#pragma weak f", "f", false, true),
        ("int v = 1;\n#pragma weak v", "v", false, true),
        ("int v;\n#pragma weak v", "v", true, true),
        (
            "extern int v;\n#pragma weak v\nint *p = &v;",
            "v",
            true,
            true,
        ),
        (
            "extern int v;\n#pragma weak w\nint *p = &v;",
            "v",
            false,
            false,
        ),
        // Clang replaces a macro in the pragma; GCC does not.
        (
            "#define N15 m15\nvoid m15(void);\n#pragma weak N15\nvoid g(void) { m15(); }",
            "m15",
            true,
            false,
        ),
        // A `static` declared after the pragma stays local.
        (
            "#pragma weak f\nstatic void f(void) {}\nvoid g(void) { f(); }",
            "f",
            false,
            false,
        ),
        // Clang emitted the reference strong before the pragma.
        (
            "extern void f(void);\nvoid g(void) { f(); }\n#pragma weak f",
            "f",
            false,
            true,
        ),
    ] {
        assert_eq!(weak(source, Clang, name), clang, "Clang: {source}");
        assert_eq!(weak(source, Gcc, name), gcc, "GCC: {source}");
    }
    // GCC: "weak declaration of 'f' must be public" once `f` is declared
    // `static`; Clang leaves the entity local and says nothing.
    for (identity, expected) in [
        (Clang, vec![]),
        (Gcc, vec![SemanticErrorKind::WeakInternal]),
    ] {
        let mut kinds = Vec::new();
        with_configuration(
            "static void f(void) {}\n#pragma weak f\nvoid g(void) { f(); }",
            gnu(Target::LinuxGnu).with_compiler_identity(identity),
            |context, _| {
                for error in context.take_pending_errors() {
                    if let TranslationError::Semantic(error) = error {
                        kinds.push(error.kind);
                    }
                }
            },
        );
        assert_eq!(kinds, expected, "{identity:?}");
    }
    // The alias form makes `a` a weak alias of `b` (`weak_pragmas.rs`).
    for identity in [Clang, Gcc] {
        with_configuration(
            "void b(void) {}\n#pragma weak a = b\n",
            gnu(Target::LinuxGnu).with_compiler_identity(identity),
            |context, s| {
                assert_eq!(context.error_count(), 0, "{identity:?}");
                assert!(s.symbols.refusals.is_empty(), "{identity:?}");
                let a = binding(context, s, "a");
                assert!(
                    s.entity_attributes(a)
                        .is_some_and(|attributes| attributes.weak),
                    "{identity:?}"
                );
                assert_eq!(
                    s.symbols
                        .aliases
                        .iter()
                        .map(|alias| (alias.binding, alias.target))
                        .collect::<Vec<_>>(),
                    [(a, binding(context, s, "b"))],
                    "{identity:?}"
                );
            },
        );
    }
}
