//! Clang's `target` multiversioning: the versions, resolver and indirect
//! function bcc makes under Clang's symbols, the order the resolver tests
//! them in, Clang's diagnostics for the declarations, where the default
//! version runs alone, GCC's identity, and programs that run the version
//! a processor selects on every arm (`semantic_analysis/attributes/
//! target_versions.rs`, `lowering/target_versions.rs`).

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        fmt::Write as _,
        path::PathBuf,
        process::{
            Command,
            Output,
        },
        sync::atomic::{
            AtomicU32,
            Ordering,
        },
    };

    use crate::native::run_native;

    const TARGET: &str = "--target=x86_64-unknown-linux-gnu";

    const VERSIONS: &str = "__attribute__((target(\"default\"))) int f(int x) { return x; \
                            }\n__attribute__((target(\"avx2\"))) int f(int x) { return x + 1; \
                            }\n__attribute__((target(\"sse4.2,popcnt\"))) int f(int x) { return x \
                            + 2; }\n__attribute__((target(\"arch=nehalem\"))) int f(int x) { \
                            return x + 3; }\n__attribute__((target(\"default\"))) static int \
                            g(int x) { return x; }\n__attribute__((target(\"bmi\"))) static int \
                            g(int x) { return -x; }\nint (*p)(int) = f;\nint h(int x) { return \
                            f(x) + g(x); }\n";

    /// Clang 23's symbols: the default version is `f`, the others `f.`
    /// with the processor and the features by priority; the indirect
    /// function `f.ifunc` and the COMDAT resolver are `weak_odr`, and a
    /// static function's are all local. Calls and addresses reach the
    /// indirect function.
    #[test]
    fn versions_have_clangs_symbols() {
        let ir = emit_ir(&[], VERSIONS);
        for line in [
            "function @f(i32 noundef) -> i32 external {",
            "function @f.avx2(i32 noundef) -> i32 external target",
            "function @f.popcnt_sse4.2(i32 noundef) -> i32 external target",
            "function @f.arch_nehalem(i32 noundef) -> i32 external target",
            "function @f.resolver() -> ptr selectany nothrow {",
            "function @f.ifunc(i32 noundef) -> i32 weak ifunc @f.resolver",
            "function @g(i32 noundef) -> i32 internal {",
            "function @g.bmi(i32 noundef) -> i32 internal target",
            "function @g.resolver() -> ptr internal nothrow {",
            "function @g.ifunc(i32 noundef) -> i32 internal ifunc @g.resolver",
            "relocs [0: @f.ifunc]",
            "call @f.ifunc(",
            "call @g.ifunc(",
        ] {
            assert!(ir.contains(line), "{line}\n{ir}");
        }
    }

    /// The resolver tests a processor just above its key feature (Nehalem
    /// above SSE4.2, below POPCNT), a version by its best feature, and
    /// versions of equal priority in the order of their first
    /// declarations, then returns the default.
    #[test]
    fn the_resolver_tests_in_clangs_priority() {
        let ir = emit_ir(&[], VERSIONS);
        let resolver = &ir[ir.find("function @f.resolver").unwrap()..];
        let at = |name: &str| resolver.find(&format!("func_addr @{name}\n")).unwrap();
        assert!(at("f.avx2") < at("f.popcnt_sse4.2"), "{resolver}");
        assert!(at("f.popcnt_sse4.2") < at("f.arch_nehalem"), "{resolver}");
        assert!(at("f.arch_nehalem") < at("f"), "{resolver}");
        assert!(
            resolver.contains("call @__cpu_indicator_init()"),
            "{resolver}"
        );
        let ties = "__attribute__((target(\"avx2,bmi\"))) int \
                    f(void);\n__attribute__((target(\"default\"))) int \
                    f(void);\n__attribute__((target(\"avx2\"))) int f(void);\nint g(void) { \
                    return f(); }\n";
        let ir = emit_ir(&[], ties);
        let resolver = &ir[ir.find("function @f.resolver").unwrap()..];
        assert!(
            resolver.find("@f.avx2_bmi").unwrap() < resolver.find("@f.avx2\n").unwrap(),
            "{resolver}"
        );
    }

    /// A unit that declares the versions makes the resolver over them, and
    /// one that refers to nothing makes none.
    #[test]
    fn declarations_and_unreferenced_functions() {
        let declared = "__attribute__((target(\"avx2\"))) int \
                        f(int);\n__attribute__((target(\"default\"))) int f(int);\nint h(void) { \
                        return f(1); }\n";
        let ir = emit_ir(&[], declared);
        assert!(
            ir.contains("function @f.avx2(i32 noundef) -> i32 external target"),
            "{ir}"
        );
        assert!(
            ir.contains("function @f.resolver() -> ptr selectany"),
            "{ir}"
        );
        let unreferenced = "__attribute__((target(\"default\"))) int f(int x) { return x; \
                            }\n__attribute__((target(\"avx2\"))) int f(int x) { return x + 1; }\n";
        let ir = emit_ir(&[], unreferenced);
        assert!(ir.contains("function @f.avx2("), "{ir}");
        assert!(!ir.contains("resolver"), "{ir}");
    }

    /// Clang's errors for declarations of a multiversioned function, in its
    /// words, at its places.
    #[test]
    fn clang_refuses_what_clang_refuses() {
        let default = "__attribute__((target(\"default\"))) int f(int x) { return 0; }\n";
        let cases: &[(&str, &str)] = &[
            (
                "__attribute__((target(\"avx2\"))) int f(int x) { return 1; \
                 }\n__attribute__((target(\"sse4.2\"))) int f(int x) { return 2; }\nint g(int x) \
                 { return f(x); }\n",
                "3:23: error: no matching function for call to 'f'",
            ),
            (
                "__attribute__((target(\"avx2\"))) int f(int x) { return 1; \
                 }\n__attribute__((target(\"sse4.2\"))) int f(int x) { return 2; }\nint g(void) { \
                 return f != 0; }\n",
                "3:22: error: reference to overloaded function could not be resolved; did you \
                 mean to call it?",
            ),
            (
                "__attribute__((target(\"avx2,bmi\"))) int f(int x) { return 1; \
                 }\n__attribute__((target(\"bmi,avx2\"))) int f(int x) { return 2; }\n",
                "2:41: error: multiversioned function redeclarations require identical target \
                 attributes",
            ),
            (
                "__attribute__((target(\"avx2\"))) int f(int x) { return 0; }\nint g(int x) { \
                 return f(x); }\n__attribute__((target(\"default\"))) int f(int x) { return 1; }\n",
                "3:40: error: function declaration cannot become a multiversioned function after \
                 first usage",
            ),
            (
                "__attribute__((target(\"default\"))) int f() { return 0; }\n",
                "1:40: error: multiversioned function must have a prototype",
            ),
            (
                "__attribute__((target(\"default\"))) int main(void) { return 0; }\n",
                "1:40: error: 'main' cannot be a multiversioned function",
            ),
            (
                "__attribute__((target(\"default\"))) int f(int x) { return 0; }\nint f(int);\n",
                "2:5: error: function declaration is missing 'target' attribute in a \
                 multiversioned function",
            ),
            (
                "__attribute__((target(\"avx2\"))) static int f(int x) { return 0; }\n",
                "2:44: error: multiversioned function declaration has a different linkage",
            ),
            (
                "__attribute__((target(\"avx2\"))) long f(int x) { return 0; }\n",
                "2:38: error: multiversioned function declaration has a different return type",
            ),
            (
                "__attribute__((target(\"avx2\"))) inline int f(int x) { return 0; }\n",
                "2:44: error: multiversioned function declaration has a different inline \
                 specification",
            ),
            (
                "__attribute__((target(\"avx2\"), weak)) int f(int x) { return 0; }\n",
                "2:43: error: attribute 'target' multiversioning cannot be combined with \
                 attribute 'weak'",
            ),
            (
                "__attribute__((target(\"no-avx2\"))) int f(int x) { return 0; }\n",
                "2:40: error: function multiversioning doesn't support feature 'no-avx2'",
            ),
            (
                "__attribute__((target(\"f16c\"))) int f(int x) { return 0; }\n",
                "2:37: error: function multiversioning doesn't support feature 'f16c'",
            ),
            (
                "__attribute__((target(\"arch=x86-64-v3\"))) int f(int x) { return 0; }\n",
                "2:47: error: function multiversioning doesn't support architecture 'x86-64-v3'",
            ),
            (
                "__attribute__((target(\"avx2\"))) int f(int x) { return 1; \
                 }\n__attribute__((target(\"avx2\"))) int f(int x) { return 2; }\n",
                // Clang's `redefinition of 'f'`, in bcc's words for any
                // redefinition.
                "3:37: error: identifier is defined more than once",
            ),
        ];
        for (index, &(case, expected)) in cases.iter().enumerate() {
            // The cases after the seventh add to a default version.
            let source = if index < 7 {
                case.to_owned()
            } else {
                format!("{default}{case}")
            };
            let output = diagnose(&source);
            assert_eq!(output.status.code(), Some(1), "{source}");
            assert!(
                text(&output.stderr).contains(expected),
                "{source}\nexpected {expected}\n{}",
                text(&output.stderr)
            );
        }
    }

    /// Clang refuses `target` versions beside `target_clones` on another
    /// declaration, a second body of a version whose first was read before
    /// the function was multiversioned, and an assembler label, as its
    /// `asm` attribute.
    #[test]
    fn clang_refuses_mixed_and_repeated_versions() {
        for (source, expected) in [
            (
                "__attribute__((target_clones(\"avx2\", \"default\"))) int f(int x) { return 0; \
                 }\n__attribute__((target(\"avx2\"))) int f(int x);\n",
                "2:37: error: multiversioning attributes cannot be combined",
            ),
            (
                "__attribute__((target(\"default\"))) int f(int x) { return 0; \
                 }\n__attribute__((target(\"avx2\"))) int f(int x) { return 1; \
                 }\n__attribute__((target_clones(\"avx2\", \"default\"))) int f(int x);\n",
                "3:55: error: multiversioning attributes cannot be combined",
            ),
            // A version whose body was read before the function was
            // multiversioned has its definition all the same.
            (
                "__attribute__((target(\"avx2\"))) int f(int x) { return 1; \
                 }\n__attribute__((target(\"default\"))) int f(int x) { return 0; \
                 }\n__attribute__((target(\"avx2\"))) int f(int x) { return 2; }\n",
                // Clang's `redefinition of 'f'`, in bcc's words for any
                // redefinition.
                "3:37: error: identifier is defined more than once",
            ),
            (
                "__attribute__((target(\"default\"))) int f(int x) __asm__(\"ff\");\n",
                "1:40: error: attribute 'target' multiversioning cannot be combined with \
                 attribute 'asm'",
            ),
        ] {
            let output = diagnose(source);
            assert_eq!(output.status.code(), Some(1), "{source}");
            assert!(
                text(&output.stderr).contains(expected),
                "{source}\nexpected {expected}\n{}",
                text(&output.stderr)
            );
        }
    }

    /// Versions Clang takes: declarations ahead of the definitions, a plain
    /// declaration before the first `target`, a version added after a call
    /// once the function is multiversioned, and the same version declared
    /// again.
    #[test]
    fn clang_takes_what_clang_takes() {
        for source in [
            "int f(int);\n__attribute__((target(\"avx2\"))) int f(int x) { return 1; \
             }\n__attribute__((target(\"default\"))) int f(int x) { return 0; }\n",
            "__attribute__((target(\"default\"))) int f(int x) { return 0; }\nint g(int x) { \
             return f(x); }\n__attribute__((target(\"avx2\"))) int f(int x) { return 1; \
             }\n__attribute__((target(\"avx2\"))) int f(int);\n",
            "__attribute__((target(\"default\"))) static inline int f(int x) { return 0; \
             }\n__attribute__((target(\"avx2\"))) static inline int f(int x) { return 1; }\nint \
             g(int x) { return f(x); }\n",
        ] {
            let output = diagnose(source);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{source}\n{}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stderr), "", "{source}");
        }
    }

    /// Where bcc makes no versions of a `static` function, its default
    /// version runs, with a warning naming why: off GNU/Linux with glibc,
    /// where Clang calls a resolver, and for a function returning a vector
    /// of 64 bytes or more whose registers a version's features change. An
    /// external function's versions another unit's resolver names, so bcc
    /// refuses them by name there instead. Vector arguments, and results
    /// the versions return alike, make versions.
    #[test]
    fn the_default_version_runs_where_bcc_makes_none() {
        let statics = "__attribute__((target(\"default\"))) static int f(int x) { return x; \
                       }\n__attribute__((target(\"avx2\"))) static int f(int x) { return x + 1; \
                       }\nint h(int x) { return f(x); }\n";
        for target in [
            "--target=x86_64-unknown-linux-musl",
            "--target=x86_64-pc-windows-msvc",
        ] {
            let output = run(target, &["-w"], statics);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            let ir = text(&output.stdout);
            assert!(!ir.contains("resolver"), "{target}\n{ir}");
            assert!(!ir.contains("f.avx2"), "{target}\n{ir}");
            assert!(ir.contains("call @f("), "{target}\n{ir}");
            let output = run(target, &[], statics);
            assert!(
                text(&output.stderr).contains("bcc makes no versions of a function on a target"),
                "{}",
                text(&output.stderr)
            );
            let output = run(target, &[], VERSIONS);
            assert_eq!(output.status.code(), Some(1), "{target}");
            assert!(
                text(&output.stderr).contains(
                    "bcc does not implement versions of an external function on a target"
                ),
                "{}",
                text(&output.stderr)
            );
        }
        let vectors = "typedef long long v8 \
                       __attribute__((vector_size(64)));\n__attribute__((target(\"default\"))) \
                       static v8 f(v8 x) { return x; }\n__attribute__((target(\"avx512f\"))) \
                       static v8 f(v8 x) { return x + 1; }\nv8 g(v8 x) { return f(x); }\n";
        let output = compile(&["-w"], vectors);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert!(!text(&output.stdout).contains("f.avx512f"));
        let output = compile(&["-Wno-psabi"], vectors);
        assert!(
            text(&output.stderr).contains(
                "returning a vector of 64 bytes or more in registers its versions' features change"
            ),
            "{}",
            text(&output.stderr)
        );
        // With AVX512F on the command line the version changes nothing.
        let ir = emit_ir(&["-w", "-mavx512f"], vectors);
        assert!(ir.contains("f.avx512f"), "{ir}");
        // Arguments travel alike in every version.
        let arguments = "typedef long long v4 \
                         __attribute__((vector_size(32)));\n__attribute__((target(\"default\"))) \
                         static int f(v4 x) { return 0; }\n__attribute__((target(\"avx2\"))) \
                         static int f(v4 x) { return 1; }\nint g(v4 x) { return f(x); }\n";
        let ir = emit_ir(&["-w"], arguments);
        assert!(ir.contains("f.avx2"), "{ir}");
    }

    /// What bcc does not implement of Clang's multiversioning it refuses by
    /// name, where reading every version alike would be wrong: versions
    /// whose parameter types differ (Clang's separate overloads, each with
    /// its own resolver), attributes that belong to one version's
    /// declaration, versions of a non-`static` inline function (emitted by
    /// each declaration's policy), block-scope declarations, an external
    /// function's versions bcc cannot make (another unit's resolver names
    /// them).
    #[test]
    fn refuses_by_name_what_bcc_does_not_implement() {
        let default = "__attribute__((target(\"default\"))) int f(int x) { return x; }\n";
        let cases: &[(&str, &str)] = &[
            (
                "__attribute__((target(\"avx2\"))) int f(double x) { return 2; }\n",
                "versions of a multiversioned function with different parameter types",
            ),
            (
                "__attribute__((target(\"avx2\"), nothrow)) int f(int x) { return 2; }\n",
                "attribute 'nothrow' on a multiversioned function",
            ),
            (
                "__attribute__((target(\"avx2\"), used)) int f(int x) { return 2; }\n",
                "attribute 'used' on a multiversioned function",
            ),
            (
                "__attribute__((target(\"avx2\"), nonnull)) int f(int x) { return 2; }\n",
                "attribute 'nonnull' on a multiversioned function",
            ),
            (
                "void g(void) { __attribute__((target(\"avx2\"))) int f(int); (void)&f; }\n",
                "a block-scope declaration of a multiversioned function",
            ),
        ];
        for &(case, expected) in cases {
            let source = format!("{default}{case}");
            let output = diagnose(&source);
            assert_eq!(output.status.code(), Some(1), "{source}");
            assert!(
                text(&output.stderr).contains(&format!("error: bcc does not implement {expected}")),
                "{source}\nexpected {expected}\n{}",
                text(&output.stderr)
            );
        }
        let inline = "__attribute__((target(\"default\"))) inline int f(void) { return 11; \
                      }\n__attribute__((target(\"avx2\"))) extern inline int f(void) { return 22; \
                      }\n";
        let vectors = "typedef int v16 \
                       __attribute__((vector_size(64)));\n__attribute__((target(\"default\"))) \
                       v16 f(v16 x) { return x; }\n__attribute__((target(\"avx2\"))) v16 f(v16 x) \
                       { return x + 1; }\n";
        for (source, expected) in [
            (
                inline,
                "a multiversioned function declared 'inline' without 'static'",
            ),
            (
                vectors,
                "versions of an external function returning a vector of 64 bytes or more in \
                 registers its versions' features change",
            ),
        ] {
            let output = diagnose(source);
            assert_eq!(output.status.code(), Some(1), "{source}");
            assert!(
                text(&output.stderr).contains(expected),
                "{source}\n{}",
                text(&output.stderr)
            );
        }
    }

    /// Clang carries out `#pragma weak` on the declaration it finds where it
    /// reads the pragma: the default version becomes weak, a later version
    /// is an error, or the overload set is never declared. bcc refuses a
    /// pragma naming an external multiversioned function by name, before,
    /// between or after its versions, as `NAME` or as `TARGET`, and one of a
    /// `static` function after its first declaration; a `static` one's
    /// pragma before all its declarations is never declared in both.
    #[test]
    fn weak_pragmas_of_a_multiversioned_function_are_refused_by_name() {
        let default = "__attribute__((target(\"default\"))) int f(void) { return 11; }\n";
        let avx2 = "__attribute__((target(\"avx2\"))) int f(void) { return 22; }\n";
        for (pragma, line) in [("#pragma weak f\n", 1), ("#pragma weak a = f\n", 1)] {
            for (source, line) in [
                (format!("{pragma}{default}{avx2}"), line),
                (format!("{pragma}{avx2}{default}"), line),
                (format!("{default}{pragma}{avx2}"), line + 1),
                (format!("{default}{avx2}{pragma}"), line + 2),
            ] {
                let stderr = text(&diagnose(&source).stderr);
                assert!(
                    stderr.contains(&format!(
                        "unit.c:{line}:14: error: bcc does not implement '#pragma weak' naming a \
                         multiversioned function"
                    )),
                    "{source}\n{stderr}"
                );
            }
        }
        let between = format!("static {avx2}#pragma weak f\nstatic {default}");
        let stderr = text(&diagnose(&between).stderr);
        assert!(
            stderr.contains(
                "unit.c:2:14: error: bcc does not implement '#pragma weak' naming a \
                 multiversioned function"
            ),
            "{stderr}"
        );
        let source =
            format!("#pragma weak f\nstatic {default}static {avx2}int g(void) {{ return f(); }}\n");
        let output = diagnose(&source);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert!(
            text(&output.stderr).contains("weak identifier 'f' never declared"),
            "{}",
            text(&output.stderr)
        );
    }

    /// Clang's overload set of two versions or more is resolved only by a
    /// call or a conversion to a function pointer: `sizeof`, `typeof` and
    /// `_Generic` refuse it. A name that already denotes an object or a
    /// typedef is no function to version, unlike an object of an enclosing
    /// block, and an empty `tune=` reads as the default.
    #[test]
    fn clang_refuses_unresolved_sets_and_other_names() {
        let versions = "__attribute__((target(\"default\"))) int f(void) { return 11; \
                        }\n__attribute__((target(\"avx2\"))) int f(void) { return 22; }\n";
        for (tail, expected) in [
            (
                "int s = sizeof(f);\n",
                "reference to overloaded function could not be resolved",
            ),
            (
                "int g(void) { return _Generic(f, int (*)(void): 1, default: 2); }\n",
                "reference to overloaded function could not be resolved",
            ),
            (
                "__typeof__(f) *p = &f;\n",
                "reference to overloaded function could not be resolved",
            ),
        ] {
            let source = format!("{versions}{tail}");
            let output = diagnose(&source);
            assert_eq!(output.status.code(), Some(1), "{source}");
            assert!(
                text(&output.stderr).contains(expected),
                "{source}\n{}",
                text(&output.stderr)
            );
        }
        // An object of an enclosing block hides the function, which the
        // inner declaration redeclares all the same, and which its block
        // then calls without a further error.
        let source = format!(
            "{versions}int g(void) {{ int f = 0; {{ extern int f(void); return f(); }} }}\n"
        );
        let stderr = text(&diagnose(&source).stderr);
        assert!(
            stderr.contains(
                "3:39: error: function declaration is missing 'target' attribute in a \
                 multiversioned function"
            ),
            "{stderr}"
        );
        assert_eq!(stderr.matches("error:").count(), 1, "{stderr}");
        for source in [
            "int f;\n__attribute__((target(\"default\"))) int f(void) { return 11; }\n",
            "typedef int f;\n__attribute__((target(\"default\"))) int f(void) { return 11; }\n",
        ] {
            assert_eq!(diagnose(source).status.code(), Some(1), "{source}");
        }
        let tune = "__attribute__((target(\"default\"))) int f(void) { return 1; \
                    }\n__attribute__((target(\"tune=\"))) int f(void) { return 2; }\n";
        let output = diagnose(tune);
        assert!(
            text(&output.stderr)
                .contains("2:38: error: multiversioned function redeclarations require identical"),
            "{}",
            text(&output.stderr)
        );
    }

    /// Clang takes `_Generic`'s controlling expression as no use of the
    /// function, keeps a valid `target` after one it ignores, and ignores
    /// attributes it does not know (`optimize`) beside versions.
    #[test]
    fn clang_takes_what_it_ignores() {
        for source in [
            "int f(void);\nint v = _Generic(f, int (*)(void): 1, default: \
             0);\n__attribute__((target(\"default\"))) int f(void) { return 11; \
             }\n__attribute__((target(\"avx2\"))) int f(void) { return 22; }\n",
            "__attribute__((target(\"no-such-feature\"), target(\"default\"))) int f(void) { \
             return 11; }\n__attribute__((target(\"avx2\"))) int f(void) { return 22; }\nint \
             g(void) { return f(); }\n",
            "__attribute__((optimize(\"O2\"))) int f(void);\n__attribute__((target(\"default\"))) \
             int f(void) { return 11; }\nint g(void) { return f(); }\n",
        ] {
            let output = diagnose(source);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{source}\n{}",
                text(&output.stderr)
            );
        }
    }

    /// An external version's body read before the function was
    /// multiversioned keeps the function's own symbol while nothing in the
    /// unit renames it, as Clang emits it; an alias of the function names
    /// that symbol, and one whose plain symbol the unit does not define, or
    /// that names a version's symbol, is refused by name.
    #[test]
    fn early_bodies_and_aliases_name_clangs_symbols() {
        let early = "__attribute__((target(\"avx2\"))) int f(void) { return 7; \
                     }\n__attribute__((target(\"default\"))) int f(void);\n";
        let ir = emit_ir(&[], early);
        assert!(ir.contains("function @f() -> i32 external target"), "{ir}");
        assert!(!ir.contains("f.avx2"), "{ir}");
        let aliased = format!("{early}int g(void) __attribute__((alias(\"f\")));\n");
        let ir = emit_ir(&[], &aliased);
        assert!(ir.contains("@g() -> i32 external alias @f"), "{ir}");
        let hot = "__attribute__((target(\"avx2\"))) int f(void) { return 11; \
                   }\n__attribute__((target(\"popcnt\"))) int f(void) { return 22; \
                   }\n__attribute__((alias(\"f\"))) int g(void);\n";
        let output = compile(&[], hot);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr)
                .contains("an alias of a multiversioned function whose plain symbol"),
            "{}",
            text(&output.stderr)
        );
        let suffix = "__attribute__((target(\"default\"))) int f(void) { return 11; \
                      }\n__attribute__((target(\"avx2\"))) int f(void) { return 22; }\nint \
                      g(void) __attribute__((alias(\"f.avx2\")));\n";
        let output = compile(&[], suffix);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr)
                .contains("bcc does not implement an alias of a version of a multiversioned"),
            "{}",
            text(&output.stderr)
        );
    }

    /// No indirect function is `dso_local`, `target` versions' `f.ifunc`
    /// included, so every unit reads its address from the GOT, as it reads
    /// one it only declares
    /// (`every_unit_sees_one_address_of_an_indirect_function`).
    /// A `used` indirect function keeps its resolver, as LLVM takes no
    /// indirect function in `llvm.compiler.used`.
    #[test]
    fn indirect_functions_are_reached_through_the_got() {
        let clones = "__attribute__((target_clones(\"avx2\", \"default\"))) int h(void) { return \
                      2; }\nint (*q(void))(void) { return h; }\n";
        let llvm = |args: &[&str], source: &str| {
            let path = temporary("unit.c");
            std::fs::write(&path, source).unwrap();
            let mut all = vec![TARGET, "-ffreestanding", "--emit=llvm"];
            all.extend_from_slice(args);
            all.push(path.to_str().unwrap());
            let output = bcc(&all);
            std::fs::remove_file(&path).unwrap();
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            text(&output.stdout)
        };
        for args in [&[][..], &["-fPIE"], &["-fPIC"], &["-fno-pic"]] {
            let ir = llvm(args, VERSIONS);
            assert!(ir.contains("@f.ifunc = weak ifunc"), "{args:?}\n{ir}");
            let ir = llvm(args, clones);
            assert!(ir.contains("@h = weak ifunc"), "{args:?}\n{ir}");
        }
        let used = "__attribute__((target_clones(\"avx2\", \"default\"), used)) int h(void) { \
                    return 2; }\nint g(void) { return h(); }\n";
        let ir = llvm(&["--compiler-identity=gcc"], used);
        let used = ir
            .lines()
            .find(|line| line.starts_with("@llvm.compiler.used"))
            .unwrap();
        assert!(used.contains("ptr @h.resolver"), "{used}");
        assert!(
            !used.contains("ptr @h,") && !used.contains("ptr @h]"),
            "{used}"
        );
    }

    /// Clang's AVX versions return a 32-byte vector in YMM, where a unit
    /// without AVX reads two XMM registers, so lowering refuses by name
    /// each call or address it emits of an external function, whose
    /// versions or resolver another object may supply whatever this unit
    /// defines: the program would compute a wrong value. A unit with the
    /// versions' features reads YMM too; `static` versions are bcc's own,
    /// which return the unit's way; arguments travel alike in every
    /// version; a reference lowering never emits (a discarded `_Generic`
    /// association or
    /// `__builtin_choose_expr` operand, an unevaluated operand, a statement
    /// a constant condition skips, an unused `static inline` function) is
    /// none.
    #[test]
    fn calls_of_versions_returning_vectors_apart_are_refused_by_name() {
        let declared = "typedef int V \
                        __attribute__((vector_size(32)));\n__attribute__((target(\"default\"))) V \
                        f(V x);\n__attribute__((target(\"avx2\"))) V f(V x);\n";
        let defined = declared.replace("V f(V x);", "V f(V x) { return x; }");
        let uses = "V g(V x) { return f(x); }\nV (*p)(V) = f;\n";
        let check = |args: &[&str], source: &str| {
            let path = temporary("unit.c");
            std::fs::write(&path, source).unwrap();
            let mut all = vec![
                TARGET,
                "-ffreestanding",
                "--emit=ir",
                "--diagnostic-format=clang",
                "-ferror-limit=0",
                "-Wno-psabi",
            ];
            all.extend_from_slice(args);
            all.push(path.to_str().unwrap());
            let output = bcc(&all);
            std::fs::remove_file(&path).unwrap();
            output
        };
        let refusal = "error: not yet supported by lowering: a call or address of a \
                       multiversioned function whose versions return a vector in other registers \
                       than this unit reads";
        let output = check(&[], &format!("{declared}{uses}"));
        assert_eq!(output.status.code(), Some(1));
        let stderr = text(&output.stderr);
        for place in ["4:19: ", "5:13: "] {
            assert!(
                stderr.contains(&format!("{place}{refusal}")),
                "{place}\n{stderr}"
            );
        }
        // A unit's own versions too, whatever their visibility and code
        // model: a preloaded library or an executable's export replaces a
        // default-visibility version, and the linker may keep another
        // unit's weak `f.ifunc` and COMDAT `f.resolver` (Clang's, from a
        // unit that defines one more version), which choose its versions.
        for args in [
            &[][..],
            &["-fPIC"],
            &["-fPIE"],
            &["-fno-pic"],
            &["-fvisibility=hidden"],
            &["-fvisibility=protected"],
            &["-fPIC", "-fvisibility=hidden"],
        ] {
            let output = check(args, &format!("{defined}{uses}"));
            assert_eq!(output.status.code(), Some(1), "{args:?}");
            assert!(
                text(&output.stderr).contains(refusal),
                "{args:?}\n{}",
                text(&output.stderr)
            );
        }
        // The dead operand of a constant conditional is lowered, as for any
        // function.
        let output = check(
            &[],
            &format!("{declared}int g(void) {{ V v = {{0}}; return (1 ? v : f(v))[0]; }}\n"),
        );
        assert_eq!(output.status.code(), Some(1));
        let unevaluated = [
            "int g(V v) { return _Generic(1, int: 0, default: f(v)[0]); }",
            "int g(V v) { return __builtin_choose_expr(1, 0, f(v)[0]); }",
            "int g(V v) { return sizeof(f(v)) + _Alignof(__typeof__(f(v))); }",
            "int g(V v) { return __builtin_types_compatible_p(__typeof__(f(v)), V); }",
            "int g(V v) { return __builtin_constant_p(f(v)); }",
            "int g(V v) { if (0) return f(v)[0]; return 0 && f(v)[0]; }",
            "static inline int h(V v) { return f(v)[0]; }",
        ];
        let mut accepted = vec![
            // The unit reads YMM too.
            (&["-mavx2"][..], format!("{declared}{uses}")),
            // No reference.
            (&[][..], declared.to_owned()),
            // `static` versions, which no other object can supply.
            (
                &[][..],
                format!("{}{uses}", defined.replace(") V f(", ") static V f(")),
            ),
            // An argument travels alike in every version.
            (
                &[][..],
                format!(
                    "{}int g(V x) {{ return f(x); }}\n",
                    declared.replace(") V f(", ") int f(")
                ),
            ),
        ];
        accepted.extend(
            unevaluated
                .iter()
                .map(|body| (&[][..], format!("{declared}{body}\n"))),
        );
        for (args, source) in accepted {
            let output = check(args, &source);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{args:?}\n{source}\n{}",
                text(&output.stderr)
            );
        }
    }

    /// The vector refusal comes where every lowering refusal comes, as on
    /// `main`: those of object initializers, which lowering defines first,
    /// before those of function bodies, each body in reading order stopping
    /// at its first refusal; the other refusals stay where they were.
    #[test]
    fn lowering_refusals_come_as_every_refusal_does() {
        let source = "typedef int V \
                      __attribute__((vector_size(32)));\n__attribute__((target(\"default\"))) V \
                      f(int);\n__attribute__((target(\"avx2\"))) V f(int);\nint g(void) { return \
                      f(1)[0] + f(2)[0]; }\nvoid *h(void) { return __builtin_stack_save(); }\nV \
                      (*p)(int) = &f;\n";
        let path = temporary("order.c");
        std::fs::write(&path, source).unwrap();
        let output = bcc(&[
            TARGET,
            "-ffreestanding",
            "--emit=ir",
            "--diagnostic-format=clang",
            "-Wno-psabi",
            path.to_str().unwrap(),
        ]);
        std::fs::remove_file(&path).unwrap();
        let stderr = text(&output.stderr);
        let places: Vec<&str> = stderr
            .lines()
            .filter(|line| line.contains(": error: "))
            .filter_map(|line| line.split(": error: ").next()?.rsplit_once("order.c:"))
            .map(|(_, place)| place)
            .collect();
        assert_eq!(places, ["6:16", "4:22", "5:24"], "{stderr}");
    }

    /// The reviewer's scenario: a unit compiled `-fPIC -fvisibility=hidden`
    /// that defines `default` and `avx2` versions and calls the function is
    /// refused, since a Clang unit that declares them and defines an
    /// `avx512f` version emits its own weak `f.ifunc` and COMDAT
    /// `f.resolver`, which the linker may keep, and whose `avx512f` version
    /// returns the vector in YMM where this unit reads two XMM registers.
    #[test]
    fn another_units_resolver_can_reach_a_units_calls() {
        let source = "typedef int V \
                      __attribute__((vector_size(32)));\n__attribute__((target(\"default\"))) V \
                      f(int k) { return (V){k}; }\n__attribute__((target(\"avx2\"))) V f(int k) { \
                      return (V){k}; }\nint check(int k) { return f(k)[0] == k; }\n";
        let path = temporary("additional.c");
        std::fs::write(&path, source).unwrap();
        for visibility in ["-fvisibility=hidden", "-fvisibility=protected"] {
            for back_end in [
                &[][..],
                &["--backend=native"],
                &["--backend=native", "--native-object"],
            ] {
                let mut args = vec![
                    TARGET,
                    "-ffreestanding",
                    "-fPIC",
                    visibility,
                    "-Wno-psabi",
                    "--diagnostic-format=clang",
                    "--emit=ir",
                ];
                args.extend_from_slice(back_end);
                args.push(path.to_str().unwrap());
                let output = bcc(&args);
                assert_eq!(output.status.code(), Some(1), "{visibility} {back_end:?}");
                assert!(
                    text(&output.stderr).contains(
                        "4:27: error: not yet supported by lowering: a call or address of a \
                         multiversioned function"
                    ),
                    "{}",
                    text(&output.stderr)
                );
            }
        }
        std::fs::remove_file(path).unwrap();
    }

    /// The vector refusal belongs to lowering, which runs only on a unit
    /// analysis read whole: a unit the error limit cuts short reports only
    /// the first errors the whole unit reports, under both identities.
    #[test]
    fn a_cut_unit_reports_no_vector_refusal() {
        let mut source = "typedef int V \
                          __attribute__((vector_size(32)));\n__attribute__((target(\"default\"))) \
                          V f(int);\n__attribute__((target(\"avx2\"))) V f(int);\nV g(void) { \
                          return f(1); }\n"
            .to_owned();
        for n in 1..=50 {
            writeln!(source, "int e{n}(void) {{ return undeclared{n}; }}").unwrap();
        }
        source.push_str(
            "__attribute__((target(\"default\"))) V f(int x) { return (V){x}; \
             }\n__attribute__((target(\"avx2\"))) V f(int x) { return (V){x}; }\n",
        );
        let path = temporary("limit.c");
        std::fs::write(&path, &source).unwrap();
        let object = temporary("limit.o");
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            let errors = |limit: &str| {
                let output = bcc(&[
                    TARGET,
                    "-ffreestanding",
                    "-c",
                    "-o",
                    object.to_str().unwrap(),
                    "--diagnostic-format=clang",
                    "-Wno-psabi",
                    identity,
                    limit,
                    path.to_str().unwrap(),
                ]);
                assert_eq!(output.status.code(), Some(1), "{identity} {limit}");
                text(&output.stderr)
                    .lines()
                    .filter(|line| line.contains(": error: ") && !line.contains("too many errors"))
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            let all = errors("-ferror-limit=0");
            assert!(
                all.iter().all(|line| !line.contains("multiversioned")),
                "{identity}: {all:#?}"
            );
            for limit in ["1", "5", "19"] {
                let some = errors(&format!("-ferror-limit={limit}"));
                assert!(
                    !some.is_empty() && all.starts_with(&some),
                    "{identity} {limit}: {some:#?}"
                );
            }
        }
        std::fs::remove_file(path).unwrap();
        assert!(!object.exists());
    }

    /// Versions passing and returning vectors of 32 bytes, and returning
    /// 64-byte ones where no version changes their registers, return what
    /// they compute on every back end, whichever version the resolver
    /// picks: every version passes and returns them as the unit does, where
    /// Clang's AVX versions return a 32-byte vector in a YMM register the
    /// caller does not read. The versions are `static`: no other object can
    /// supply one, nor a resolver.
    #[test]
    fn versions_pass_and_return_wide_vectors_as_their_callers_do() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            eprintln!("skipping: indirect functions run on x86-64 GNU/Linux");
            return;
        }
        let program = |bytes: usize, texts: &[&str]| {
            let mut source = format!("typedef int V __attribute__((vector_size({bytes})));\n");
            for text in texts {
                writeln!(
                    source,
                    "__attribute__((target(\"{text}\"))) static V f(V x) {{ return x * 2; }}"
                )
                .unwrap();
            }
            writeln!(
                source,
                "int main(void) {{ V x; for (int i = 0; i < {lanes}; i++) x[i] = i + 1; V y = \
                 f(x); for (int i = 0; i < {lanes}; i++) if (y[i] != 2 * x[i]) return 1; return \
                 0; }}",
                lanes = bytes / 4
            )
            .unwrap();
            source
        };
        let cases = [
            (32, &["default", "avx2", "avx512f"][..]),
            (64, &["default", "sse4.2", "popcnt"][..]),
        ];
        for (bytes, texts) in cases {
            let source = temporary("wide.c");
            std::fs::write(&source, program(bytes, texts)).unwrap();
            for arm in [
                &[][..],
                &["--backend=native"],
                &["--backend=native", "--native-object"],
            ] {
                let executable = temporary("wide.exe");
                let mut args = vec![
                    "-w",
                    source.to_str().unwrap(),
                    "-o",
                    executable.to_str().unwrap(),
                ];
                args.extend_from_slice(arm);
                let output = bcc(&args);
                assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(run.status.code(), Some(0), "{bytes} {texts:?} {arm:?}");
                std::fs::remove_file(executable).unwrap();
            }
            std::fs::remove_file(source).unwrap();
        }
    }

    /// A version's body calls with its version's features, as Clang's
    /// does: it may pass and return vectors of 32 and 64 bytes to a helper
    /// whose `target` has the features the version has (an AVX-512
    /// intrinsic, say), though the unit's own features lack them.
    #[test]
    fn version_bodies_call_with_their_versions_features() {
        let source = r#"typedef int V32 __attribute__((vector_size(32)));
typedef int V64 __attribute__((vector_size(64)));
__attribute__((target("avx2"))) static V32 twice32(V32 x) { return x + x; }
__attribute__((target("avx512f"))) static V64 twice64(V64 x) { return x + x; }
__attribute__((target("default"))) int f(const int *p) { return p[0]; }
__attribute__((target("avx2"))) int f(const int *p) {
  V32 x; __builtin_memcpy(&x, p, 32); return twice32(x)[0];
}
__attribute__((target("avx512dq"))) int f(const int *p) {
  V64 x; __builtin_memcpy(&x, p, 64); return twice64(x)[0];
}
"#;
        let ir = emit_ir(&["-w"], source);
        for call in ["call @twice32(", "call @twice64("] {
            assert!(ir.contains(call), "{call}\n{ir}");
        }
    }

    /// A version's or `target_clones` clone's body calls a function pointer
    /// as its own instruction set has the callee take and return vectors,
    /// which neither compiler can know otherwise: the `call_indirect`'s
    /// signature is the AVX2 callee definition's, whose 32-byte result
    /// comes back whole in YMM0, not the unit's pair of XMM registers. A
    /// direct call passes them as the callee takes them, from a version to
    /// an external `target("avx2")` function and from a clone to a
    /// `static` one without `target`. Where the processor has AVX2 the
    /// program runs the AVX2 bodies on every back end and checks every
    /// lane.
    #[test]
    fn version_bodies_call_pointers_with_their_versions_features() {
        let source = r#"typedef int V __attribute__((vector_size(32)));
__attribute__((target("avx2"), noinline)) static V twice(V x) { return x + x; }
__attribute__((target("avx2"))) V thrice(V x) { return x + x + x; }
__attribute__((noinline)) static V less(V x) { return x - 1; }
V (*volatile pointer)(V) = twice;
__attribute__((target("default"))) int f(const int *p) { return 0; }
__attribute__((target("avx2"))) int f(const int *p) {
  V x; __builtin_memcpy(&x, p, 32);
  V y = pointer(x), z = thrice(x);
  for (int i = 0; i < 8; i++) if (y[i] != 2 * p[i] || z[i] != 3 * p[i]) return i + 1;
  return 0;
}
__attribute__((target_clones("default", "avx2"))) int g(const int *p) {
  if (!__builtin_cpu_supports("avx2")) return 0;
  V x; __builtin_memcpy(&x, p, 32);
  V y = pointer(x), w = less(x);
  for (int i = 0; i < 8; i++) if (y[i] != 2 * p[i] || w[i] != p[i] - 1) return i + 11;
  return 0;
}
int main(void) {
  int in[8];
  for (int i = 0; i < 8; i++) in[i] = i + 1;
  int r = f(in);
  return r ? r : g(in);
}
"#;
        let ir = emit_ir(&["-w"], source);
        let definition = ir
            .lines()
            .find_map(|line| line.strip_prefix("function @twice("))
            .and_then(|rest| rest.split_once(") internal"))
            .map_or_else(
                || panic!("no definition of twice\n{ir}"),
                |(parameters, _)| format!("({parameters})"),
            );
        assert!(definition.contains("wide"), "{definition}");
        let mut body = "";
        let mut checked = 0;
        for line in ir.lines() {
            if let Some(name) = line.strip_prefix("function @") {
                body = name.split_once('(').map_or(name, |(name, _)| name);
            } else if line.trim_start().starts_with("call_indirect") && body.contains(".avx2") {
                let (_, signature) = line.split_once(" : ").unwrap();
                assert_eq!(signature, definition, "{body}\n{ir}");
                checked += 1;
            }
        }
        assert_eq!(checked, 2, "{ir}");
        let avx2 = std::fs::read_to_string("/proc/cpuinfo").is_ok_and(|cpu| {
            cpu.lines()
                .find_map(|line| line.strip_prefix("flags"))
                .is_some_and(|flags| flags.split_whitespace().any(|flag| flag == "avx2"))
        });
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) || !avx2
        {
            eprintln!("note: skipping the run, which needs AVX2 on x86-64 GNU/Linux");
            return;
        }
        let path = temporary("pointers.c");
        std::fs::write(&path, source).unwrap();
        for arm in [
            &["-O0"][..],
            &["-O2"],
            &["--backend=native"],
            &["--backend=native", "--native-object"],
        ] {
            let executable = temporary("pointers.exe");
            let mut args = vec![
                "-w",
                path.to_str().unwrap(),
                "-o",
                executable.to_str().unwrap(),
            ];
            args.extend_from_slice(arm);
            let output = bcc(&args);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{arm:?}: {}",
                text(&output.stderr)
            );
            let run = run_native(&mut Command::new(&executable)).unwrap();
            std::fs::remove_file(&executable).unwrap();
            assert_eq!(run.status.code(), Some(0), "{arm:?}: {run:?}");
        }
        std::fs::remove_file(path).unwrap();
    }

    /// A function has one address in a program: in each unit that takes
    /// it, in code or in initialized data, whether the unit defines the
    /// indirect function or only declares it, under GNU ld and the bundled
    /// LLD, in a position-independent executable and in one at a fixed
    /// address, on every back end, for a plain `ifunc`, `target_clones` and
    /// Clang's `target` versions. GNU ld fills the GOT and initialized data
    /// of a position-independent executable with the chosen function and
    /// gives a PC-relative reference the PLT entry, so every unit takes the
    /// address from the GOT. Clang's own units, which reference an indirect
    /// function they define PC-relative, compare unequal there.
    #[test]
    fn every_unit_sees_one_address_of_an_indirect_function() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            eprintln!("skipping: indirect functions link on x86-64 GNU/Linux");
            return;
        }
        let gnu_ld = std::path::Path::new("/usr/bin/ld.bfd").is_file();
        if !gnu_ld {
            eprintln!("skipping the GNU ld links: no /usr/bin/ld.bfd");
        }
        let uses = "int (*lib_pointer(void))(void) { return f; }\nint lib_call(void) { return \
                    f(); }\nint (*lib_data)(void) = f;\n";
        let main = "int (*lib_pointer(void))(void);\nint lib_call(void);\nextern int \
                    (*lib_data)(void);\nint (*exe_data)(void) = f;\nint main(void) { int \
                    (*p)(void) = f; return p == lib_pointer() && p == lib_data && p == exe_data \
                    && p() == 7 && lib_call() == 7 ? 0 : 99; }\n";
        let plain = "typedef int Fn(void);\nstatic int body(void) { return 7; }\nstatic Fn \
                     *resolve(void) { return body; }\nint f(void) \
                     __attribute__((ifunc(\"resolve\")));\n";
        let clones =
            "__attribute__((target_clones(\"avx2\", \"default\"))) int f(void) { return 7; }\n";
        let versions = "__attribute__((target(\"default\"))) int f(void) { return 7; \
                        }\n__attribute__((target(\"avx2\"))) int f(void) { return 7; }\n";
        let declared = "__attribute__((target(\"default\"))) int \
                        f(void);\n__attribute__((target(\"avx2\"))) int f(void);\n";
        let kinds = [
            ("plain", format!("{plain}{uses}"), "int f(void);\n"),
            ("clones", format!("{clones}{uses}"), "int f(void);\n"),
            ("versions", format!("{versions}{uses}"), declared),
        ];
        let arms: &[&[&str]] = &[
            &[],
            &["--backend=native"],
            &["--backend=native", "--native-object"],
        ];
        let modes: &[(&str, &str)] = &[("-fPIE", "-pie"), ("-fno-pic", "-no-pie")];
        let mut linkers: Vec<&[&str]> = vec![&[]];
        if gnu_ld {
            linkers.push(&["--linker=bfd"]);
        }
        let mut failures = Vec::new();
        for (kind, library, header) in &kinds {
            let lib = temporary("lib.c");
            std::fs::write(&lib, library).unwrap();
            let exe = temporary("exe.c");
            std::fs::write(&exe, format!("{header}{main}")).unwrap();
            for arm in arms {
                for &(code, link) in modes {
                    let objects = [&lib, &exe].map(|source| {
                        let object = source.with_extension("o");
                        let mut args = vec![
                            code,
                            "-c",
                            source.to_str().unwrap(),
                            "-o",
                            object.to_str().unwrap(),
                        ];
                        args.extend_from_slice(arm);
                        let output = bcc(&args);
                        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
                        object
                    });
                    for linker in &linkers {
                        let program = temporary("program.exe");
                        let mut args = vec![link];
                        args.extend_from_slice(linker);
                        args.extend(objects.iter().map(|object| object.to_str().unwrap()));
                        args.extend(["-o", program.to_str().unwrap()]);
                        let output = bcc(&args);
                        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
                        let run = run_native(&mut Command::new(&program)).unwrap();
                        if run.status.code() != Some(0) {
                            failures.push(format!("{kind} {arm:?} {code} {linker:?}"));
                        }
                        std::fs::remove_file(&program).unwrap();
                    }
                    for object in objects {
                        std::fs::remove_file(object).unwrap();
                    }
                }
            }
            std::fs::remove_file(lib).unwrap();
            std::fs::remove_file(exe).unwrap();
        }
        assert!(failures.is_empty(), "unequal addresses: {failures:#?}");
    }

    /// Clang names a version that only tunes `f.` and tests nothing for it:
    /// the resolver returns it or the default, whichever was declared first,
    /// once no version of a higher priority matched.
    #[test]
    fn a_version_that_only_tunes_stands_beside_the_default() {
        for (first, second, chosen) in [
            ("tune=haswell", "default", "@f."),
            ("default", "tune=haswell", "@f"),
        ] {
            let source = format!(
                "__attribute__((target(\"{first}\"))) int f(void) {{ return 1; \
                 }}\n__attribute__((target(\"{second}\"))) int f(void) {{ return 2; \
                 }}\n__attribute__((target(\"avx2\"))) int f(void) {{ return 3; }}\nint g(void) \
                 {{ return f(); }}\n"
            );
            let ir = emit_ir(&[], &source);
            let resolver = &ir[ir.find("function @f.resolver").unwrap()..];
            let returned: Vec<&str> = resolver
                .lines()
                .filter_map(|line| line.split("func_addr ").nth(1))
                .collect();
            assert_eq!(returned.len(), 2, "{resolver}");
            assert_eq!(returned[0], "@f.avx2", "{resolver}");
            assert_eq!(returned[1], chosen, "{resolver}");
        }
    }

    /// Clang reports a fault of an earlier declaration once it reads the
    /// declaration that makes the function multiversioned, after a
    /// directive between them.
    #[test]
    fn earlier_declaration_faults_follow_what_comes_before_the_trigger() {
        let source = "__attribute__((noinline)) __attribute__((target(\"avx2\"))) int \
                      f(void);\n#warning reached\n__attribute__((target(\"default\"))) int \
                      f(void);\n";
        let stderr = text(&diagnose(source).stderr);
        let warning = stderr.find("reached").unwrap();
        let error = stderr
            .find("cannot be combined with attribute 'noinline'")
            .unwrap();
        assert!(warning < error, "{stderr}");
    }

    /// GCC knows `target` multiversioning in C++ only: its identity keeps
    /// reading another definition as a redefinition, and `default` as no
    /// options.
    #[test]
    fn gcc_identity_keeps_gccs_c() {
        let output = run(TARGET, &["--compiler-identity=gcc"], VERSIONS);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains("defined more than once"),
            "{}",
            text(&output.stderr)
        );
        let lone = "__attribute__((target(\"default\"))) int f(int x) { return x; }\nint g(void) \
                    { return f(1); }\n";
        let output = run(TARGET, &["--compiler-identity=gcc"], lone);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(text(&output.stderr), "");
        assert!(!text(&output.stdout).contains("resolver"));
    }

    /// Each version's static objects are its own, named as Clang names
    /// them: after the plain function for a body emitted before the
    /// function was multiversioned, else after the version's symbol.
    #[test]
    fn each_version_has_its_own_statics() {
        let statics = "__attribute__((target(\"bmi\"))) int f(void) { static int n; return ++n; \
                       }\n__attribute__((target(\"avx2\"))) int f(void) { static int n; return \
                       ++n; }\n__attribute__((target(\"default\"))) int f(void) { static int n; \
                       return ++n; }\n";
        let ir = emit_ir(&[], statics);
        for line in [
            "global @f.n internal",
            "global @f.avx2.n internal",
            "global @f.n.1 internal",
        ] {
            assert!(ir.contains(line), "{line}\n{ir}");
        }
    }

    /// The program runs the version Clang's resolver selects, on every back
    /// end and object writer and in the interpreter: for a processor the
    /// program describes itself (its own `__cpu_model` and an empty
    /// `__cpu_indicator_init`, which the link takes before the runtime's),
    /// so that the choice is the same on every host, and on this host's.
    #[test]
    fn programs_run_the_selected_version_on_every_arm() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            eprintln!("skipping: indirect functions run on x86-64 GNU/Linux");
            return;
        }
        let program = "#include <stdio.h>\n#ifdef MODEL\nstruct { unsigned vendor, type, subtype, \
                       features[1]; } __cpu_model = {1, 0, SUBTYPE, {FEATURES}};\nunsigned \
                       __cpu_features2[3];\nvoid __cpu_indicator_init(void) \
                       {}\n#endif\n__attribute__((target(\"default\"))) int f(int x) { static int \
                       n; return x * 10 + ++n; }\n__attribute__((target(\"avx2\"))) int f(int x) \
                       { return x > 0 ? f(x - 1) + 100 : 7; \
                       }\n__attribute__((target(\"arch=haswell\"))) int f(int x) { return 2000 + \
                       x; }\n__attribute__((target(\"sse4.2\"))) int f(int x) { return 3000 + x; \
                       }\nint (*p)(int) = f;\nint main(void) {\n  printf(\"%d %d\\n\", f(2), \
                       p(3));\n  return 0;\n}\n";
        let source = temporary("versions.c");
        std::fs::write(&source, program).unwrap();
        let source = source.to_str().unwrap();
        // Haswell (subtype 13) runs its version; AVX2 (bit 10) and SSE4.2
        // (bit 8) the AVX2 one; SSE4.2 its own; nothing the default.
        let models: &[(&str, &str, &str)] = &[
            ("13", "0", "2002 2003\n"),
            ("0", "1280", "207 307\n"),
            ("0", "256", "3002 3003\n"),
            ("0", "0", "21 32\n"),
        ];
        let arms: &[&[&str]] = &[
            &[],
            &["--opt=bcc"],
            &["--backend=native"],
            &["--backend=native", "--opt=bcc", "--native-object"],
            &["--backend=native", "-fPIC", "-fstack-protector-all"],
        ];
        for &(subtype, features, expected) in models {
            let subtype = format!("-DSUBTYPE={subtype}");
            let features = format!("-DFEATURES={features}");
            for arm in arms {
                let executable = temporary("versions.exe");
                let executable = executable.to_str().unwrap();
                let mut args = vec![
                    "-DMODEL", &subtype, &features, "-w", source, "-o", executable,
                ];
                args.extend_from_slice(arm);
                let output = bcc(&args);
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{arm:?}: {}",
                    text(&output.stderr)
                );
                let run = run_native(&mut Command::new(executable)).unwrap();
                assert_eq!(text(&run.stdout), expected, "{subtype} {features} {arm:?}");
                std::fs::remove_file(executable).unwrap();
            }
            for opt in ["--opt=none", "--opt=bcc"] {
                let output = bcc(&[
                    "-DMODEL",
                    &subtype,
                    &features,
                    "-w",
                    "--interpret",
                    opt,
                    source,
                ]);
                assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
                assert_eq!(text(&output.stdout), expected, "{subtype} {features}");
            }
        }
        // This host's processor, as the runtime reads it.
        #[cfg(target_arch = "x86_64")]
        let expected = if std::arch::is_x86_feature_detected!("avx2") {
            None
        } else if std::arch::is_x86_feature_detected!("sse4.2") {
            Some("3002 3003\n")
        } else {
            Some("21 32\n")
        };
        #[cfg(not(target_arch = "x86_64"))]
        let expected = Some("21 32\n");
        let executable = temporary("versions.exe");
        let executable = executable.to_str().unwrap();
        let output = bcc(&["-w", source, "-o", executable]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let run = run_native(&mut Command::new(executable)).unwrap();
        // A Haswell runs its own version, any other AVX2 processor the
        // AVX2 one.
        match expected {
            | Some(expected) => assert_eq!(text(&run.stdout), expected),
            | None => assert!(
                ["2002 2003\n", "207 307\n"].contains(&text(&run.stdout).as_str()),
                "{}",
                text(&run.stdout)
            ),
        }
        std::fs::remove_file(executable).unwrap();
        std::fs::remove_file(source).unwrap();
    }

    fn emit_ir(args: &[&str], source: &str) -> String {
        let output = compile(args, source);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
    }

    /// Analyzes `source` for x86-64 Linux with Clang's diagnostic format,
    /// reporting every error.
    fn diagnose(source: &str) -> Output {
        let path = temporary("unit.c");
        std::fs::write(&path, source).unwrap();
        let output = bcc(&[
            TARGET,
            "-ffreestanding",
            "-fsyntax-only",
            "--diagnostic-format=clang",
            "-ferror-limit=0",
            path.to_str().unwrap(),
        ]);
        std::fs::remove_file(&path).unwrap();
        output
    }

    /// Lowers `source` for x86-64 Linux with `args`, printing its IR.
    fn compile(args: &[&str], source: &str) -> Output {
        run(TARGET, args, source)
    }

    /// Lowers `source` for `target` with `args`, freestanding, printing its
    /// IR: lowering's refusals and every diagnostic come before it.
    fn run(target: &str, args: &[&str], source: &str) -> Output {
        let path = temporary("unit.c");
        std::fs::write(&path, source).unwrap();
        let mut all = vec![target, "-ffreestanding", "--emit=ir"];
        all.extend_from_slice(args);
        all.push(path.to_str().unwrap());
        let output = bcc(&all);
        std::fs::remove_file(&path).unwrap();
        output
    }

    fn bcc(args: &[&str]) -> Output {
        run_native(
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(args)
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE"),
        )
        .unwrap()
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "bcc-target-versions-{}-{n}-{name}",
            std::process::id()
        ))
    }
}
