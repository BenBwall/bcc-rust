//! GNU `target_clones`: the versions and resolver each identity makes, with
//! its compiler's symbol names and linkage, the diagnostics each gives for
//! the list, the refusals by name, and programs that run the version the
//! processor's features select on every arm (`lowering/multiversion.rs`).

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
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

    const CLONES: &str = "__attribute__((target_clones(\"sse4.2\", \"default\", \"avx2\")))\nint \
                          f(int x) { return x + 1; }\n__attribute__((target_clones(\"popcnt\", \
                          \"default\")))\nstatic int g(int x) { return x * 2; }\nint (*p)(int) = \
                          f;\nint h(int x) { return f(x) + g(x); }\n";

    /// Clang's symbols: `f.<feature>.<n>` numbered without `default`, which
    /// takes the last number, a COMDAT resolver, and `f` and `f.ifunc` weak
    /// indirect functions; a static function's are all local.
    #[test]
    fn clang_names_and_links_versions_as_clang() {
        let ir = emit_ir(&["--compiler-identity=clang"], CLONES);
        for line in [
            "function @f(i32 noundef) -> i32 weak ifunc @f.resolver",
            "function @f.sse4.2.0(i32 noundef) -> i32 external target",
            "function @f.default.2(i32 noundef) -> i32 external {",
            "function @f.avx2.1(i32 noundef) -> i32 external target",
            "function @f.resolver() -> ptr selectany nothrow {",
            "function @f.ifunc(i32 noundef) -> i32 weak ifunc @f.resolver",
            "function @g(i32 noundef) -> i32 internal ifunc @g.resolver",
            "function @g.popcnt.0(i32 noundef) -> i32 internal target \"+popcnt\" {",
            "function @g.resolver() -> ptr internal nothrow {",
        ] {
            assert!(ir.contains(line), "{line}\n{ir}");
        }
    }

    /// GCC's symbols: `f.<feature>` with `_` for `.`, local to the unit that
    /// defines them, a COMDAT resolver and a global indirect function; a
    /// unit that only declares `f` refers to the versions.
    #[test]
    fn gcc_names_and_links_versions_as_gcc() {
        let ir = emit_ir(&["--compiler-identity=gcc"], CLONES);
        for line in [
            "function @f(i32 noundef) -> i32 external ifunc @f.resolver",
            "function @f.sse4_2(i32 noundef) -> i32 internal target",
            "function @f.default(i32 noundef) -> i32 internal {",
            "function @f.avx2(i32 noundef) -> i32 internal target",
            "function @f.resolver() -> ptr selectany nothrow {",
            "function @g.popcnt(i32 noundef) -> i32 internal target \"+popcnt\" {",
        ] {
            assert!(ir.contains(line), "{line}\n{ir}");
        }
        assert!(!ir.contains("f.ifunc"), "{ir}");
        // A call of `f` in its own versions calls that version.
        let recursive = "__attribute__((target_clones(\"avx2\", \"default\"))) int f(int x) { \
                         return x ? f(x - 1) : 0; }\n";
        let ir = emit_ir(&["--compiler-identity=gcc"], recursive);
        assert!(ir.contains("call @f.avx2("), "{ir}");
        assert!(ir.contains("call @f.default("), "{ir}");
        let ir = emit_ir(&["--compiler-identity=clang"], recursive);
        assert!(!ir.contains("call @f.avx2("), "{ir}");
        let declared = "__attribute__((target_clones(\"avx2\", \"default\"))) int f(int);\nint \
                        h(void) { return f(1); }\n";
        let ir = emit_ir(&["--compiler-identity=gcc"], declared);
        assert!(
            ir.contains("function @f.avx2(i32 noundef) -> i32 external target"),
            "{ir}"
        );
        assert!(
            !ir.contains("function @f.avx2(i32 noundef) -> i32 internal"),
            "{ir}"
        );
        assert!(
            ir.contains("function @f.resolver() -> ptr selectany"),
            "{ir}"
        );
    }

    /// The resolver tests the features in the compiler's order, not the
    /// list's: AVX2 before SSE4.2 whichever comes first.
    #[test]
    fn the_resolver_tests_in_priority_order() {
        let ir = emit_ir(&["--compiler-identity=clang"], CLONES);
        let resolver = &ir[ir.find("function @f.resolver").unwrap()..];
        let avx2 = resolver.find("func_addr @f.avx2.1").unwrap();
        let sse = resolver.find("func_addr @f.sse4.2.0").unwrap();
        let default = resolver.find("func_addr @f.default.2").unwrap();
        assert!(avx2 < sse && sse < default, "{resolver}");
        // `avx2` is bit 10 of `__cpu_model`'s feature word at offset 12.
        assert!(
            resolver.contains("call @__cpu_indicator_init()"),
            "{resolver}"
        );
    }

    /// Each compiler's diagnostics for the list, in its words.
    #[test]
    fn each_identity_diagnoses_the_list_in_its_words() {
        let cases: &[(&str, &str, &str)] = &[
            (
                "\"avx2\", \"sse4.2\"",
                "'target_clones' multiversioning requires a default target",
                "'default' target was not set",
            ),
            (
                "\"bogus\", \"default\"",
                "unsupported 'bogus' in the 'target_clones' attribute string; 'target_clones' \
                 attribute ignored",
                "attribute 'target_clone' argument 'bogus' is unknown",
            ),
            (
                "\"f16c\", \"default\"",
                "unsupported 'f16c' in the 'target_clones' attribute string",
                "ISA 'f16c' is not supported in 'target' attribute, use 'arch=' syntax",
            ),
            (
                "\"default\", \"default\"",
                "version list contains duplicate entries",
                "multiple 'default' targets were set",
            ),
            (
                "\"avx2\"",
                "'target_clones' multiversioning requires a default target",
                "single 'target_clones' attribute is ignored",
            ),
            (
                "\"avx2\", 3",
                "expected string literal as argument of 'target_clones' attribute",
                "'target_clones' attribute argument not a string constant",
            ),
            (
                "\"avx2,default\", \"sse4.2\"",
                "mixing 'target_clones' specifier mechanisms is permitted for GCC compatibility",
                "",
            ),
        ];
        for &(list, clang, gcc) in cases {
            let source = format!(
                "__attribute__((target_clones({list}))) int f(int x) {{ return x; }}\nint h(int \
                 x) {{ return f(x); }}\n"
            );
            for (identity, wanted) in [("clang", clang), ("gcc", gcc)] {
                let output = compile(&[&format!("--compiler-identity={identity}")], &source);
                let stderr = text(&output.stderr);
                if wanted.is_empty() {
                    assert!(
                        !stderr.contains("target_clones"),
                        "{identity} {list}: {stderr}"
                    );
                } else {
                    assert!(stderr.contains(wanted), "{identity} {list}: {stderr}");
                }
            }
        }
        // `target_clones` with `target` on one function.
        let both = "__attribute__((target(\"sse4.2\"), target_clones(\"avx2\", \"default\"))) int \
                    f(int x) { return x; }\n";
        let stderr = text(&compile(&["--compiler-identity=clang"], both).stderr);
        assert!(
            stderr.contains("'target_clones' and 'target' attributes are not compatible"),
            "{stderr}"
        );
        let stderr = text(&compile(&["--compiler-identity=gcc"], both).stderr);
        assert!(
            stderr.contains(
                "ignoring attribute 'target_clones' because it conflicts with attribute 'target'"
            ),
            "{stderr}"
        );
        // `always_inline` (and under Clang `noinline`) with `target_clones`.
        let inlined = "__attribute__((always_inline, target_clones(\"avx2\", \"default\"))) \
                       static inline int f(int x) { return x; }\nint g(int x) { return f(x); }\n";
        let stderr = text(&compile(&["--compiler-identity=clang"], inlined).stderr);
        assert!(
            stderr.contains(
                "attribute 'target_clones' multiversioning cannot be combined with attribute \
                 'always_inline'"
            ),
            "{stderr}"
        );
        let stderr = text(&compile(&["--compiler-identity=gcc"], inlined).stderr);
        assert!(
            stderr.contains(
                "ignoring attribute 'target_clones' because it conflicts with attribute \
                 'always_inline'"
            ),
            "{stderr}"
        );
        let later = "__attribute__((target_clones(\"avx2\", \"default\"), always_inline)) static \
                     inline int f(int x) { return x; }\nint g(int x) { return f(x); }\n";
        let output = compile(&["--compiler-identity=gcc"], later);
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains(
                "ignoring attribute 'always_inline' because it conflicts with attribute \
                 'target_clones'"
            ),
            "{stderr}"
        );
        assert!(text(&output.stdout).contains("f.resolver"), "{stderr}");
        let reversed = "__attribute__((target_clones(\"avx2\", \"default\"), target(\"sse4.2\"))) \
                        int f(int x) { return x; }\n";
        let stderr = text(&compile(&["--compiler-identity=clang"], reversed).stderr);
        assert!(
            stderr.contains("'target' and 'target_clones' attributes are not compatible"),
            "{stderr}"
        );
        let stderr = text(&compile(&["--compiler-identity=gcc"], reversed).stderr);
        assert!(
            stderr.contains(
                "ignoring attribute 'target' because it conflicts with attribute 'target_clones'"
            ),
            "{stderr}"
        );
    }

    /// Where bcc makes no versions but the compiler would, the default
    /// version runs, a correct translation, with a warning that names why,
    /// as on `main`: other targets, processor versions, GCC's repeated
    /// entries, external inline definitions, wide vectors, a label address
    /// in a static object under Clang, and Clang's lone `target("default")`.
    #[test]
    fn what_bcc_does_not_make_runs_its_default_version() {
        let plain =
            "__attribute__((target_clones(\"avx2\", \"default\"))) int f(int x) { return x; }\n";
        for target in [
            "x86_64-pc-windows-msvc",
            "x86_64-w64-mingw32",
            "x86_64-unknown-linux-musl",
        ] {
            let output = run(&format!("--target={target}"), &[], plain);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            let stderr = text(&output.stderr);
            assert!(stderr.contains("attribute ignored"), "{target}: {stderr}");
            assert!(!text(&output.stdout).contains("resolver"), "{target}");
        }
        let cases = [
            (
                "clang",
                "__attribute__((target_clones(\"arch=haswell\", \"default\"))) int f(int x) { \
                 return x; }\n",
                "for a processor (`arch=`)",
            ),
            (
                "gcc",
                "__attribute__((target_clones(\"avx2\", \"avx2\", \"default\"))) int f(int x) { \
                 return x; }\n",
                "whose list repeats a feature",
            ),
            (
                "gcc",
                "__attribute__((target_clones(\"avx2\", \"default\"))) inline int f(int x) { \
                 return x; }\nint h(int x) { return f(x); }\n",
                "whose definition is an inline definition",
            ),
            (
                "clang",
                "typedef int v8 \
                 __attribute__((vector_size(32)));\n__attribute__((target_clones(\"avx2\", \
                 \"default\"))) v8 f(v8 x) { return x; }\n",
                "passing or returning a vector of 32 bytes or more",
            ),
            (
                "clang",
                JUMP_TABLE,
                "that saves a label's address in a static object",
            ),
        ];
        for (identity, source, wanted) in cases {
            let output = compile(&[&format!("--compiler-identity={identity}")], source);
            let stderr = text(&output.stderr);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{identity} {source}: {stderr}"
            );
            assert!(stderr.contains(wanted), "{identity} {source}: {stderr}");
            assert!(!text(&output.stdout).contains("resolver"), "{source}");
        }
        let output = compile(
            &["--compiler-identity=gcc"],
            "__attribute__((target(\"default\"))) int f(int x) { return x; }\n",
        );
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert!(text(&output.stderr).is_empty(), "{}", text(&output.stderr));
    }

    /// A function whose static table holds its labels' addresses: GCC
    /// cannot copy it, and Clang's versions would share the default's
    /// table.
    const JUMP_TABLE: &str = "__attribute__((target_clones(\"xop\", \"default\"))) int f(int x) \
                              {\n  static void *const t[] = { &&zero, &&one };\n  goto *t[x != \
                              0];\nzero:\n  return 1;\none:\n  return 2;\n}\n";

    /// What each compiler refuses, and what GCC's identity makes, beside
    /// other attributes: GCC refuses to copy a body whose static object
    /// holds a label's address; Clang refuses `target_clones` beside
    /// `visibility`, `weak`, `constructor`, `section` and most other
    /// declaration attributes, and an alias of the function; GCC gives every
    /// symbol the default visibility, makes an alias one more indirect
    /// function and registers the default version as the constructor.
    #[test]
    fn other_attributes_get_each_compilers_answer() {
        let stderr = text(&compile(&["--compiler-identity=gcc"], JUMP_TABLE).stderr);
        assert!(
            stderr.contains("clones for 'target_clones' attribute cannot be created"),
            "{stderr}"
        );
        for attribute in [
            "visibility(\"hidden\")",
            "weak",
            "constructor",
            "section(\"sx\")",
            "cold",
            "used",
        ] {
            let source = format!(
                "__attribute__((target_clones(\"avx2\", \"default\"), {attribute})) void f(void) \
                 {{}}\n"
            );
            let output = compile(&["--compiler-identity=clang"], &source);
            let stderr = text(&output.stderr);
            assert!(
                stderr
                    .contains("attribute 'target_clones' multiversioning cannot be combined with"),
                "{attribute}: {stderr}"
            );
        }
        let alias = "__attribute__((target_clones(\"avx2\", \"default\"))) int f(void) { return \
                     7; }\nextern __typeof__(f) g __attribute__((alias(\"f\")));\n";
        let stderr = text(&compile(&["--compiler-identity=clang"], alias).stderr);
        assert!(stderr.contains("alias must point to a defined"), "{stderr}");
        let ir = emit_ir(&["--compiler-identity=gcc"], alias);
        assert!(
            ir.contains("function @g() -> i32 external ifunc @f.resolver"),
            "{ir}"
        );
        let hidden = "__attribute__((target_clones(\"avx2\", \"default\"), \
                      visibility(\"hidden\"))) int f(void) { return 7; }\n";
        let ir = emit_ir(&["--compiler-identity=gcc"], hidden);
        assert!(!ir.contains("hidden"), "{ir}");
        let ir = emit_ir(
            &["--compiler-identity=gcc", "-fvisibility=hidden"],
            plain_clone(),
        );
        assert!(!ir.contains("hidden"), "{ir}");
        let ir = emit_ir(
            &["--compiler-identity=clang", "-fvisibility=hidden"],
            plain_clone(),
        );
        for symbol in ["@f(", "@f.ifunc(", "@f.resolver(", "@f.avx2.0("] {
            let line = ir.lines().find(|line| line.contains(symbol)).unwrap();
            assert!(line.contains("hidden"), "{line}");
        }
        let constructor = "static int count;\n__attribute__((constructor, target_clones(\"avx2\", \
                           \"default\"))) static void tick(void) { ++count; }\n";
        let ir = emit_ir(&["--compiler-identity=gcc"], constructor);
        assert!(ir.contains("constructor @tick.default"), "{ir}");
    }

    /// The loader runs a resolver before a static executable has the
    /// thread pointer the stack protector's canary lives behind, so the
    /// resolver bcc writes gets no protector, no hooks and no sanitizer
    /// under the options that would add them, as Clang's gets none; without
    /// them it is unmarked, as before.
    #[test]
    fn resolvers_get_no_protection() {
        let ir = emit_ir(
            &["--compiler-identity=clang", "-fstack-protector-all"],
            CLONES,
        );
        assert!(
            ir.contains("function @f.resolver() -> ptr selectany nothrow no_stack_protector {"),
            "{ir}"
        );
        let ir = emit_ir(
            &["--compiler-identity=gcc", "-finstrument-functions"],
            CLONES,
        );
        assert!(
            ir.contains("function @f.resolver() -> ptr selectany nothrow no_instrument {"),
            "{ir}"
        );
    }

    fn plain_clone() -> &'static str {
        "__attribute__((target_clones(\"avx2\", \"default\"))) int f(void) { return 7; }\n"
    }

    /// The program runs the version the processor's features select, on
    /// every back end and object writer, under each identity, with the
    /// results GCC's build prints; the interpreter, whose processor is
    /// modeled, prints the same results.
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
        #[cfg(target_arch = "x86_64")]
        let (avx2, sse42, popcnt) = (
            std::arch::is_x86_feature_detected!("avx2"),
            std::arch::is_x86_feature_detected!("sse4.2"),
            std::arch::is_x86_feature_detected!("popcnt"),
        );
        #[cfg(not(target_arch = "x86_64"))]
        let (avx2, sse42, popcnt) = (false, false, false);
        let program =
            "#include <stdio.h>\nvoid *volatile where;\n__attribute__((target_clones(\"sse4.2\", \
             \"default\", \"avx2\")))\nint f(int x) { here: where = &&here; return x > 0 ? f(x - \
             1) + 1 : 0; }\n__attribute__((target_clones(\"sse3\", \"popcnt\", \
             \"default\")))\nstatic int g(int x) { here: where = &&here; return x * 2; }\nint \
             (*p)(int) = f;\nint main(void) {\n  long a, b;\n  int r = f(3) + p(4);\n  a = (char \
             *)where - (char *)main;\n  r += g(5);\n  b = (char *)where - (char *)main;\n  \
             printf(\"%d\\n\", r);\n  fprintf(stderr, \"%ld %ld\\n\", a, b);\n  return 0;\n}\n";
        let source = temporary("clones.c");
        std::fs::write(&source, program).unwrap();
        let source = source.to_str().unwrap();
        for identity in ["clang", "gcc"] {
            let gcc = identity == "gcc";
            let name = |function: &str, feature: &str, index: u32| {
                if gcc {
                    format!("{function}.{}", feature.replace('.', "_"))
                } else {
                    format!("{function}.{feature}.{index}")
                }
            };
            let f = if avx2 {
                name("f", "avx2", 1)
            } else if sse42 {
                name("f", "sse4.2", 0)
            } else {
                name("f", "default", 2)
            };
            let g = if popcnt {
                name("g", "popcnt", 1)
            } else {
                name("g", "default", 2)
            };
            for arm in [
                &[][..],
                &["--opt=bcc"],
                &["--backend=native"],
                &["--backend=native", "--opt=bcc", "--native-object"],
                &["--backend=native", "-fPIC", "-finstrument-functions"],
                &["--backend=native", "-fstack-protector-all"],
            ] {
                let executable = temporary("clones.exe");
                let executable = executable.to_str().unwrap();
                let identity_flag = format!("--compiler-identity={identity}");
                let mut args = vec![identity_flag.as_str(), "-w", source, "-o", executable];
                args.extend_from_slice(arm);
                let output = bcc(&args);
                if arm.contains(&"-finstrument-functions") && !output.status.success() {
                    // The hooks come from the C library's profiling support,
                    // which the build may lack.
                    assert!(
                        text(&output.stderr).contains("__cyg_profile"),
                        "{}",
                        text(&output.stderr)
                    );
                    continue;
                }
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{identity} {arm:?}: {}",
                    text(&output.stderr)
                );
                let run = run_native(&mut Command::new(executable)).unwrap();
                assert_eq!(text(&run.stdout), "17\n", "{identity} {arm:?}");
                let offsets: Vec<i64> = text(&run.stderr)
                    .split_whitespace()
                    .map(|offset| offset.parse().unwrap())
                    .collect();
                let symbols = symbols(executable);
                let main = symbols
                    .iter()
                    .find(|(_, symbol)| symbol == "main")
                    .unwrap()
                    .0;
                let ran: Vec<String> = offsets
                    .iter()
                    .map(|offset| containing(&symbols, main.wrapping_add_signed(*offset)))
                    .collect();
                assert_eq!(ran, [f.clone(), g.clone()], "{identity} {arm:?}");
                std::fs::remove_file(executable).unwrap();
            }
            for opt in ["--opt=none", "--opt=bcc"] {
                let output = bcc(&[
                    &format!("--compiler-identity={identity}"),
                    "-w",
                    "--interpret",
                    opt,
                    source,
                ]);
                assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
                assert_eq!(text(&output.stdout), "17\n");
            }
        }
        std::fs::remove_file(source).unwrap();
    }

    /// A clone's direct call of a function that is not multiversioned
    /// passes and receives its wide vectors in the callee's registers, the
    /// clone's own features notwithstanding: a 64-byte result that Clang's
    /// convention returns whole comes back in the YMM (or XMM) registers of
    /// a callee with fewer features than the clone, which the callee's
    /// signature names, where LLVM would read ZMM0 (or YMM0 and YMM1) by
    /// the clone's; so does a call an inliner moves into such code. GCC's
    /// convention returns it in memory, which every clone reaches. A clone
    /// without the callee's registers is refused by name. The interpreter
    /// runs the calls as the direct calls they are.
    #[test]
    fn clone_direct_calls_use_the_callees_vector_registers() {
        let program = |clones: &str, callee: &str| {
            format!(
                "typedef int V __attribute__((vector_size(64)));\n{callee} \
                 __attribute__((noinline)) static V twice(int k) {{ V y; for (int j = 0; j < 16; \
                 j++) y[j] = 2 * (k + j + 1); return y; }}\nV (*volatile pointer)(int) = \
                 twice;\n__attribute__((target_clones({clones}))) int f(void) {{ V y = twice(0); \
                 for (int j = 0; j < 16; j++) if (y[j] != 2 * (j + 1)) return j + 1; return 0; \
                 }}\nint main(void) {{ return f(); }}\n"
            )
        };
        let avx512 = program(
            "\"default\", \"avx512f\"",
            "__attribute__((target(\"avx2\")))",
        );
        let avx2 = program("\"default\", \"avx2\"", "");
        // The callee's signature names its own registers, and every clone
        // calls it directly with that signature.
        let check = |ir: &str, pieces: &str, clones: [&str; 2]| {
            let definition = ir
                .lines()
                .find(|line| line.starts_with("function @twice("))
                .unwrap_or_else(|| panic!("no twice in {ir}"));
            assert!(
                definition.contains(&format!("vector, wide, {pieces})")),
                "{definition}"
            );
            for clone in clones {
                let body = &ir[ir.find(&format!("function @{clone}(")).unwrap()..];
                let body = &body[..body.find("\n}").unwrap()];
                assert!(body.contains("call @twice("), "{clone}: {ir}");
                assert!(!body.contains("call_indirect"), "{clone}: {ir}");
            }
        };
        check(
            &emit_ir(&["-mavx2"], &avx512),
            "ymm_pieces",
            ["f.avx512f.0", "f.default.1"],
        );
        check(
            &emit_ir(&[], &avx2),
            "xmm_pieces",
            ["f.avx2.0", "f.default.1"],
        );
        // Without wider code in the unit nothing is named.
        let plain = program("\"default\", \"sse4.2\"", "");
        assert!(!emit_ir(&[], &plain).contains("_pieces"));
        // The interpreter, whose modeled processor picks a clone, calls the
        // function directly and gets its value.
        for (source, flags) in [(&avx512, &["-mavx2"][..]), (&avx2, &[][..])] {
            let path = temporary("interpret.c");
            std::fs::write(&path, source).unwrap();
            for opt in ["--opt=none", "--opt=bcc"] {
                let mut args = vec![TARGET, "-w", "--interpret", opt, path.to_str().unwrap()];
                args.extend_from_slice(flags);
                let output = bcc(&args);
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{args:?}: {}",
                    text(&output.stderr)
                );
            }
            std::fs::remove_file(path).unwrap();
        }
        // GCC returns the vector in memory whatever the features.
        let gcc = emit_ir(&["--compiler-identity=gcc", "-mavx2"], &avx512);
        assert!(!gcc.contains("_pieces"), "{gcc}");
        assert!(!emit_ir(&["--compiler-identity=gcc"], &avx2).contains("_pieces"));
        // A default clone without AVX cannot read the YMM register a callee
        // with AVX2 returns a 32-byte vector in, but takes the vector it
        // passes in memory, as the unit's features have it.
        let narrow = |result: &str, body: &str, call: &str| {
            format!(
                "typedef int V \
                 __attribute__((vector_size(32)));\n__attribute__((target(\"avx2\"), noinline)) \
                 static {result} twice(V x) {{ {body} }}\n{result} (*volatile pointer)(V) = \
                 twice;\n__attribute__((target_clones(\"avx2\", \"default\"))) int f(V *p) {{ \
                 return {call}; }}\n"
            )
        };
        let output = compile(&[], &narrow("V", "return x + x;", "twice(*p)[0]"));
        assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
        assert!(
            text(&output.stderr).contains("between functions of which only one has AVX"),
            "{}",
            text(&output.stderr)
        );
        let output = compile(&[], &narrow("int", "return x[0] + x[7];", "twice(*p)"));
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            eprintln!("skipping the runs: indirect functions run on x86-64 GNU/Linux");
            return;
        }
        #[cfg(target_arch = "x86_64")]
        let (has_avx2, has_avx512) = (
            std::arch::is_x86_feature_detected!("avx2"),
            std::arch::is_x86_feature_detected!("avx512f"),
        );
        #[cfg(not(target_arch = "x86_64"))]
        let (has_avx2, has_avx512) = (false, false);
        // A helper that calls it, inlined into code with wider registers
        // (a clone, or a plain `target` function), which every inliner may
        // do: the call keeps the callee's signature.
        let inlined = |caller: &str| {
            format!(
                "typedef int V \
                 __attribute__((vector_size(64)));\n__attribute__((target(\"avx2\"), noinline)) \
                 static V twice(int k) {{ V y; for (int j = 0; j < 16; j++) y[j] = 2 * (k + j + \
                 1); return y; }}\n__attribute__((always_inline)) static inline int check(void) \
                 {{ V y = twice(0); for (int j = 0; j < 16; j++) if (y[j] != 2 * (j + 1)) return \
                 j + 1; return 0; }}\n{caller} int f(void) {{ return check(); }}\nint main(void) \
                 {{ return f(); }}\n"
            )
        };
        let wrapped = inlined("__attribute__((target_clones(\"default\", \"avx512f\")))");
        let plain = inlined("__attribute__((target(\"avx512f\")))");
        for source in [&wrapped, &plain] {
            let ir = emit_ir(&["-mavx2"], source);
            assert!(
                ir.contains("vector, wide, ymm_pieces), i32 noundef)"),
                "{ir}"
            );
        }
        for (source, flags, needs) in [
            (&avx512, &["-mavx2"][..], has_avx512),
            (&avx2, &[][..], has_avx2),
            (&wrapped, &["-mavx2"], has_avx512),
            (&plain, &["-mavx2"], has_avx512),
        ] {
            if !needs {
                eprintln!("skipping a run whose clone needs a feature this processor lacks");
                continue;
            }
            let path = temporary("wide.c");
            std::fs::write(&path, source).unwrap();
            for identity in ["clang", "gcc"] {
                for arm in [
                    &["-O0"][..],
                    &["-O2"],
                    &["-O2", "--opt=bcc"],
                    &["--backend=native"],
                    &["--backend=native", "-O2"],
                    &["--backend=native", "--native-object"],
                ] {
                    let executable = temporary("wide.exe");
                    let identity = format!("--compiler-identity={identity}");
                    let mut args = vec![
                        identity.as_str(),
                        "-w",
                        path.to_str().unwrap(),
                        "-o",
                        executable.to_str().unwrap(),
                    ];
                    args.extend_from_slice(flags);
                    args.extend_from_slice(arm);
                    let output = bcc(&args);
                    assert_eq!(
                        output.status.code(),
                        Some(0),
                        "{args:?}: {}",
                        text(&output.stderr)
                    );
                    let run = run_native(&mut Command::new(&executable)).unwrap();
                    std::fs::remove_file(&executable).unwrap();
                    assert_eq!(run.status.code(), Some(0), "{args:?}: {run:?}");
                }
            }
            std::fs::remove_file(path).unwrap();
        }
    }

    /// In a unit with code whose vector registers are wider than a
    /// function's, a call through a pointer names the calling code's own
    /// registers for a whole vector result by the rule a definition names
    /// its own, so a call from code with the callee's features has the
    /// callee's signature exactly: `musttail` through a pointer is kept and
    /// a tail call through one stays a jump. The interpreter, which keeps a
    /// result in memory, runs every such call, a pointer call from wider
    /// code too, as it did before the registers were named.
    #[test]
    fn pointer_calls_name_the_calling_codes_registers() {
        let program = |caller: &str, call: &str| {
            format!(
                "typedef int V \
                 __attribute__((vector_size(64)));\n__attribute__((target(\"avx512f\"))) int \
                 wider(int x) {{ return x + 1; }}\n__attribute__((noinline)) V twice(int k) {{ V \
                 y; for (int j = 0; j < 16; j++) y[j] = 2 * (k + j + 1); return y; }}\nV \
                 (*volatile p)(int) = twice;\n{caller} __attribute__((noinline)) V g(int k) {{ \
                 {call} }}\nint main(void) {{ V y = g(3); for (int j = 0; j < 16; j++) if (y[j] \
                 != 2 * (3 + j + 1)) return j + 1; return 0; }}\n"
            )
        };
        let musttail = program("", "__attribute__((musttail)) return p(k);");
        let tail = program("", "return p(k);");
        let wider = "typedef int V \
                     __attribute__((vector_size(64)));\n__attribute__((target(\"avx512f\"))) int \
                     wider(int x) { return x + 1; }\n__attribute__((noinline)) V twice(int k) { V \
                     y; for (int j = 0; j < 16; j++) y[j] = 2 * (k + j + 1); return y; }\nV \
                     (*volatile p)(int) = twice;\n__attribute__((target(\"avx2\"), noinline)) int \
                     g(int k) { V y = p(k); for (int j = 0; j < 16; j++) if (y[j] != 2 * (k + j + \
                     1)) return j + 1; return 0; }\nint main(void) { return g(3); }\n"
            .to_owned();
        let ir = emit_ir(&[], &tail);
        let definition = ir
            .lines()
            .find(|line| line.starts_with("function @twice("))
            .unwrap_or_else(|| panic!("no twice in {ir}"));
        let call = ir
            .lines()
            .find(|line| line.contains("call_indirect"))
            .unwrap_or_else(|| panic!("no pointer call in {ir}"));
        assert!(definition.contains("vector, wide, xmm_pieces)"), "{ir}");
        assert!(call.contains("vector, wide, xmm_pieces)"), "{ir}");
        // `musttail` keeps the call on every back end.
        let path = temporary("musttail.c");
        std::fs::write(&path, &musttail).unwrap();
        for backend in ["--backend=llvm", "--backend=native"] {
            let assembly = temporary("musttail.s");
            let output = bcc(&[
                TARGET,
                "-ffreestanding",
                "-w",
                "-S",
                backend,
                path.to_str().unwrap(),
                "-o",
                assembly.to_str().unwrap(),
            ]);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{backend}: {}",
                text(&output.stderr)
            );
            std::fs::remove_file(assembly).unwrap();
        }
        std::fs::remove_file(path).unwrap();
        for source in [&musttail, &tail, &wider] {
            let path = temporary("pointer.c");
            std::fs::write(&path, source).unwrap();
            for opt in ["--opt=none", "--opt=bcc"] {
                let output = bcc(&[TARGET, "-w", "--interpret", opt, path.to_str().unwrap()]);
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{opt}: {}",
                    text(&output.stderr)
                );
            }
            std::fs::remove_file(path).unwrap();
        }
    }

    /// The code symbols of `executable` by address, from `nm`.
    fn symbols(executable: &str) -> Vec<(u64, String)> {
        let output = Command::new("nm")
            .args(["--defined-only", executable])
            .output()
            .unwrap();
        let mut symbols: Vec<(u64, String)> = text(&output.stdout)
            .lines()
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                let address = u64::from_str_radix(parts.next()?, 16).ok()?;
                let kind = parts.next()?;
                let name = parts.next()?;
                matches!(kind, "t" | "T").then(|| (address, name.to_owned()))
            })
            .collect();
        symbols.sort();
        symbols
    }

    /// The code symbol whose code holds `address`.
    fn containing(symbols: &[(u64, String)], address: u64) -> String {
        symbols
            .iter()
            .take_while(|(start, _)| *start <= address)
            .last()
            .map_or_else(String::new, |(_, name)| name.clone())
    }

    fn emit_ir(args: &[&str], source: &str) -> String {
        let output = compile(args, source);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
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
            "bcc-target-clones-{}-{n}-{name}",
            std::process::id()
        ))
    }
}
