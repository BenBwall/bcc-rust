//! GNU nested functions under the GCC identity, on every back end: the IR
//! interpreter (unoptimized and with bcc's optimizer), LLVM at `-O0` and
//! `-O2`, and the native back end. `tests/fixtures/programs/nested_functions.c`
//! prints what GCC prints, and so do `nested_label_addresses.c` and
//! `tests/fixtures/programs/nested_statement_expressions.c`, the latter on
//! wasm32 too.
//! The Clang identity rejects them as Clang does, and what bcc does not
//! implement yet is refused, never miscompiled.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        path::{
            Path,
            PathBuf,
        },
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

    const GCC: &str = "--compiler-identity=gcc";

    const EXPECTED: &str = "cleanup 42\n2 33 8\n7 10 8 16 120\n8 42\n42 122 27 15001\nexit 42\n";

    #[test]
    fn nested_functions_match_gcc_on_every_back_end() {
        if !linux_host() {
            eprintln!("skipping: the fixture runs on an x86-64 GNU/Linux host");
            return;
        }
        prints_on_every_back_end(&fixture("nested_functions.c"), EXPECTED);
    }

    /// Nested functions use their definers' variably modified objects and
    /// types: what GCC prints.
    #[test]
    fn nested_variably_modified_uses_match_gcc_on_every_back_end() {
        if !linux_host() {
            eprintln!("skipping: the fixture runs on an x86-64 GNU/Linux host");
            return;
        }
        prints_on_every_back_end(
            &fixture("nested_variably_modified.c"),
            "303022 101020\n18867 41682\n318\n119 127\n50\n",
        );
    }

    const GOTOS: &str =
        "unwind 42 x y\n42\n37 25\n105 100\n21 22 23\n65 1005\n4\n4008 -1000\n9999\n";

    /// Non-local gotos print what GCC prints: no cleanup runs, objects keep
    /// the values the nested function left, and the stack is as it was at
    /// the call.
    #[test]
    fn nested_gotos_match_gcc_on_every_back_end() {
        if !linux_host() {
            eprintln!("skipping: the fixture runs on an x86-64 GNU/Linux host");
            return;
        }
        prints_on_every_back_end(&fixture("nested_gotos.c"), GOTOS);
    }

    /// A nested function takes the address of a label of a function around
    /// it, and that function's `goto *` jumps there: what GCC prints.
    /// Reduced from `gcc.c-torture/execute/920415-1.c` and `920721-4.c`.
    #[test]
    fn nested_label_addresses_match_gcc_on_every_back_end() {
        if !linux_host() {
            eprintln!("skipping: the fixture runs on an x86-64 GNU/Linux host");
            return;
        }
        prints_on_every_back_end(
            &fixture("nested_label_addresses.c"),
            "42\n-1 10 20 30 -1\n1 2 1 2 1 1 2 2\n111 111 11 11 1 1\n1005 1075\n406\n",
        );
    }

    const OUTER_LABELS: &str = "int pick(int n) {\n  __label__ a, b;\n  void *choose(int n) { \
                                return n ? &&b : &&a; }\n  void *again(void) { return &&b; }\n  \
                                if (n > 1) goto *again();\n  goto *choose(n);\na:\n  return \
                                10;\nb:\n  return 20;\n}\nint main(void) { return pick(0) + \
                                pick(1) + pick(2) != 50; }\n";

    /// The address of a label of a function around a nested one is read
    /// from the record of the label's function, which stores each such
    /// `block_addr` there on entry and lists the label as a computed goto
    /// target although it takes no address in its own text. No object
    /// outside the function's code names the label, so nothing has to
    /// follow the code into a COMDAT or a section of its own. Nothing
    /// about it depends on the target, so MinGW and WebAssembly compile it
    /// too.
    #[test]
    fn an_outer_label_address_is_read_from_the_definers_record() {
        let output = check(&[GCC, "--emit=ir"], OUTER_LABELS);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let module = text(&output.stdout);
        assert!(!module.contains("\nglobal "), "{module}");
        assert!(!module.contains("blockaddress("), "{module}");
        let (definer, nested) = module
            .split_once("function @choose.0")
            .expect("the nested functions follow their definer");
        // One store of each label's address, in the function it belongs to.
        assert_eq!(definer.matches("block_addr label").count(), 2, "{module}");
        assert!(!nested.contains("block_addr"), "{module}");
        // `choose` reads both words of the record, `again` one.
        assert_eq!(nested.matches("load.ptr").count(), 3, "{module}");
        let dispatch = module
            .lines()
            .find(|line| line.contains("indirect_br"))
            .unwrap_or_default();
        assert_eq!(dispatch.matches("block").count(), 2, "{module}");
        for mode in ["--opt=none", "--opt=bcc"] {
            let output = check(&[GCC, "--interpret", mode], OUTER_LABELS);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        }
        for flags in [
            &["--target=x86_64-w64-windows-gnu", "--backend=llvm"][..],
            &["--target=x86_64-w64-windows-gnu", "--backend=native"],
            &["--target=wasm32-wasip1"],
        ] {
            let output = check(&[&[GCC, "--emit=asm"][..], flags].concat(), OUTER_LABELS);
            assert!(
                output.status.success(),
                "{flags:?}: {}",
                text(&output.stderr)
            );
        }
    }

    /// A function whose labels a nested function names, by `&&` and in a
    /// static table, with each kind of definition.
    const LABELLED_BODY: &str = "(int n) { __label__ a, b; void *p(int n) { static void *const \
                                 t[] = { &&a, &&b }; return n ? &&b : t[n]; } void *q(int n) { \
                                 return n ? &&b : &&a; } if (n > 1) goto *q(n - 2); goto *p(n); \
                                 a: return 10; b: return 20; }\n";

    const LABELLED_MAIN: &str =
        "int main(void) { return !(f(0) == 10 && f(1) == 20 && f(2) == 10 && f(3) == 20); }\n";

    /// Whatever kind of definition the label's function is, the module
    /// verifies and each label address names the function that holds the
    /// body: an inline definition without an external one (C99 §6.7.4p6)
    /// emits no body, and its nested functions go with it; one that is
    /// `always_inline` keeps a private body, which has the labels. A
    /// relocation once named the bodiless external function ("label 0 does
    /// not exist").
    #[test]
    fn label_addresses_name_the_emitted_body_of_every_definition() {
        for (definition, body) in [
            ("int f", "function @f(i32 noundef) -> i32 external {"),
            ("static int f", "function @f(i32 noundef) -> i32 internal {"),
            ("inline int f", ""),
            (
                "extern inline int f",
                "function @f(i32 noundef) -> i32 external {",
            ),
            (
                "static inline int f",
                "function @f(i32 noundef) -> i32 internal {",
            ),
            ("__attribute__((gnu_inline)) extern inline int f", ""),
            (
                "__attribute__((weak)) int f",
                "function @f(i32 noundef) -> i32 weak {",
            ),
            (
                "__attribute__((always_inline)) inline int f",
                "function @f.always_inline(i32 noundef) -> i32 internal alwaysinline {",
            ),
            (
                "__attribute__((always_inline, gnu_inline)) extern inline int f",
                "function @f.always_inline(i32 noundef) -> i32 internal alwaysinline {",
            ),
        ] {
            let source = format!("{definition}{LABELLED_BODY}{LABELLED_MAIN}");
            for flags in [
                &["--emit=ir", "--opt=none"][..],
                &["--emit=ir", "--opt=bcc"],
                &["--emit=llvm", "-O0"],
                &["--emit=llvm", "-O2"],
                &["--emit=asm", "--backend=native"],
            ] {
                // The linkage of each definition is the ELF target's.
                let output = check(
                    &[
                        &[GCC, "-std=gnu11", "--target=x86_64-unknown-linux-gnu"][..],
                        flags,
                    ]
                    .concat(),
                    &source,
                );
                assert!(
                    output.status.success(),
                    "{definition} {flags:?}: {}",
                    text(&output.stderr)
                );
                if flags != ["--emit=ir", "--opt=none"] {
                    continue;
                }
                let module = text(&output.stdout);
                if body.is_empty() {
                    // No body, so no nested function and no table either.
                    assert!(!module.contains("@p.0"), "{definition}\n{module}");
                    assert!(!module.contains("blockaddress("), "{definition}\n{module}");
                    continue;
                }
                assert!(module.contains(body), "{definition}\n{module}");
                let name = body
                    .strip_prefix("function ")
                    .and_then(|rest| rest.split('(').next())
                    .unwrap_or_default();
                for label in ["label0", "label1"] {
                    let relocation = format!("blockaddress({name}, {label})");
                    assert!(module.contains(&relocation), "{definition}\n{module}");
                }
            }
        }
    }

    /// A `used` nested function goes with the body around it, as in GCC,
    /// which emits neither for an inline definition without an external
    /// one (C99 §6.7.4p6) or, when it optimizes, for an unused static
    /// function. Emitted alone, its static table named a label of the
    /// bodiless function ("@p.t: label 0 does not exist").
    #[test]
    fn a_used_nested_function_goes_with_the_body_around_it() {
        let nested = "(void) { __label__ a; __attribute__((used)) void *p(void) { static void \
                      *const t = &&a; return t; } a: return 0; }\nint main(void) { return 0; }\n";
        for definition in ["inline int f", "static int f"] {
            let source = format!("{definition}{nested}");
            for flags in [
                &["--emit=ir", "--opt=none"][..],
                &["--emit=ir", "--opt=bcc"],
                &["--emit=llvm", "-O0"],
                &["--emit=llvm", "-O2"],
                &["--emit=asm", "--backend=native"],
                &["--emit=asm", "--target=wasm32-wasip1"],
                &["--interpret"],
            ] {
                let output = check(&[&[GCC, "-std=gnu11"][..], flags].concat(), &source);
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{definition} {flags:?}: {}",
                    text(&output.stderr)
                );
                if flags == ["--emit=ir", "--opt=none"] {
                    let module = text(&output.stdout);
                    assert!(!module.contains("@p"), "{definition}\n{module}");
                    assert!(!module.contains("blockaddress("), "{definition}\n{module}");
                }
            }
        }
    }

    /// `&&a` in an operand of `sizeof` is not evaluated (C99 §6.5.3.4p2),
    /// so the definition is the copy LLVM's inliner expands that it is
    /// without it: the program links without an external definition, as
    /// with GCC at `-O2`. Every definition with a `&&` was once left out
    /// ("undefined symbol: f"). One that stores the address still is.
    #[test]
    fn an_unevaluated_label_address_leaves_an_inline_body_usable() {
        let unevaluated = "extern inline __attribute__((gnu_inline)) int f(void) { \
                           (void)sizeof(&&a); a: return 42; }\nint main(void) { return f() != 42; \
                           }\n";
        let evaluated = unevaluated.replace("(void)sizeof(&&a)", "void *volatile p = &&a");
        for (source, external) in [(unevaluated, false), (evaluated.as_str(), true)] {
            let output = check(&[GCC, "--emit=llvm", "--llvm-opt=O2"], source);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let module = text(&output.stdout);
            let copy = module.contains("define available_externally i32 @f()");
            assert_eq!(copy, !external, "{module}");
        }
        if !linux_host() {
            eprintln!("skipping: the program runs on an x86-64 GNU/Linux host");
            return;
        }
        let input = temporary("sizeof.c");
        std::fs::write(&input, unevaluated).unwrap();
        for mode in ["--llvm-opt=O2", "-O2"] {
            let executable = temporary("sizeof.exe");
            let built = bcc(&[
                GCC,
                mode,
                input.to_str().unwrap(),
                "-o",
                executable.to_str().unwrap(),
            ]);
            assert!(built.status.success(), "{mode}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{mode}");
            std::fs::remove_file(executable).unwrap();
        }
        std::fs::remove_file(input).unwrap();
    }

    /// An inline definition and the external definition another unit
    /// supplies, compiled and linked as GCC links them: the program calls
    /// one of the two bodies, and both jump through the addresses their
    /// nested functions return.
    #[test]
    fn an_inline_definition_with_outer_label_addresses_links_and_runs() {
        if !linux_host() {
            eprintln!("skipping: the program runs on an x86-64 GNU/Linux host");
            return;
        }
        let user = temporary("inline.c");
        let provider = temporary("provider.c");
        std::fs::write(&user, format!("inline int f{LABELLED_BODY}{LABELLED_MAIN}")).unwrap();
        std::fs::write(&provider, format!("int f{LABELLED_BODY}")).unwrap();
        for mode in [
            &["-O0"][..],
            &["-O2"],
            &["--backend=native"],
            &["--backend=native", "--opt=bcc"],
        ] {
            let executable = temporary("inline.exe");
            let built = bcc(&[
                &[
                    GCC,
                    "-std=gnu11",
                    user.to_str().unwrap(),
                    provider.to_str().unwrap(),
                    "-o",
                    executable.to_str().unwrap(),
                ][..],
                mode,
            ]
            .concat());
            assert!(built.status.success(), "{mode:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{mode:?}");
            std::fs::remove_file(executable).unwrap();
        }
        std::fs::remove_file(user).unwrap();
        std::fs::remove_file(provider).unwrap();
    }

    /// Two units each define the same Microsoft inline function, whose
    /// nested function takes the address of its label, and the linker
    /// keeps one COMDAT definition. Nothing outside the discarded copy may
    /// name its code: a constant holding the label's address once did
    /// ("relocation against symbol in discarded section: .text$f").
    #[test]
    fn duplicate_inline_definitions_with_outer_label_addresses_link_on_mingw() {
        let linker = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/llvm/bin")
            .join(if cfg!(windows) { "lld.exe" } else { "ld.lld" });
        if !linker.exists() {
            eprintln!("skipping: no bundled LLD at {}", linker.display());
            return;
        }
        let definition = "__declspec(dllexport) inline int f(void) { __label__ a; void *p(void) { \
                          return &&a; } goto *p(); a: return 10; }\n";
        for backend in ["--backend=llvm", "--backend=native"] {
            let root = temporary("comdat");
            std::fs::create_dir_all(root.join("include")).unwrap();
            std::fs::write(root.join("include/windows.h"), "").unwrap();
            let mut objects = Vec::new();
            for unit in ["a", "b"] {
                let source = root.join(format!("{unit}.c"));
                let object = root.join(format!("{unit}.obj"));
                std::fs::write(
                    &source,
                    format!("{definition}int {unit}(void) {{ return f(); }}\n"),
                )
                .unwrap();
                let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
                _ = command
                    .args([GCC, "--target=x86_64-w64-windows-gnu", backend, "-c"])
                    .arg(&source)
                    .arg("-o")
                    .arg(&object)
                    .env("NO_COLOR", "1")
                    .env_remove("CPATH")
                    .env_remove("C_INCLUDE_PATH");
                if !cfg!(windows) {
                    // The units use no system header; assembling a native
                    // object still needs a MinGW sysroot selector.
                    _ = command.env("MINGW_ROOT", &root);
                }
                let built = run_native(&mut command).unwrap();
                assert!(built.status.success(), "{backend}: {}", text(&built.stderr));
                objects.push(object);
            }
            let library = run_native(
                Command::new(&linker)
                    .args([
                        "-flavor",
                        "link",
                        "/dll",
                        "/noentry",
                        "/nodefaultlib",
                        "/opt:ref",
                    ])
                    .arg(format!("/out:{}", root.join("f.dll").display()))
                    .args(&objects),
            )
            .unwrap();
            assert!(
                library.status.success(),
                "{backend}: {}{}",
                text(&library.stdout),
                text(&library.stderr)
            );
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// A function in a section of its own that nothing calls is collected
    /// with everything it refers to, as GCC's is, although a nested
    /// function takes the address of its label: a constant in a section
    /// shared with a live function's once held that address and kept the
    /// dead code, and its undefined reference, in the link.
    #[test]
    fn outer_label_addresses_keep_no_dead_section_alive() {
        if !linux_host() {
            eprintln!("skipping: the program links and runs on an x86-64 GNU/Linux host");
            return;
        }
        let body = |result: &str| {
            format!(
                "(void) {{ __label__ a; void *p(void) {{ return &&a; }} goto *p(); a: return \
                 {result}; }}\n"
            )
        };
        let main = "int main(void) { return live() != 10; }\n";
        let split = format!(
            "extern int missing(void);\nint live{}int dead{}{main}",
            body("10"),
            body("missing()")
        );
        let placed = format!(
            "extern int missing(void);\n__attribute__((section(\".text.live\"))) int \
             live{}__attribute__((section(\".text.dead\"))) int dead{}{main}",
            body("10"),
            body("missing()")
        );
        for (source, flags) in [
            (&split, &["-ffunction-sections", "-O0"][..]),
            (&split, &["-ffunction-sections", "-O2"]),
            (&placed, &["-O0"]),
            (&placed, &["--backend=native"]),
        ] {
            let input = temporary("gc.c");
            let executable = temporary("gc.exe");
            std::fs::write(&input, source).unwrap();
            let built = bcc(&[
                &[
                    GCC,
                    "-Wl,--gc-sections",
                    input.to_str().unwrap(),
                    "-o",
                    executable.to_str().unwrap(),
                ][..],
                flags,
            ]
            .concat());
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}");
            std::fs::remove_file(executable).unwrap();
            std::fs::remove_file(input).unwrap();
        }
    }

    /// Labels of different functions have different addresses (GCC manual,
    /// "Labels as Values"), on WebAssembly too, where an address is that
    /// of a byte reserved for the label: every function once numbered its
    /// labels from one, so the first label of each compared equal, and
    /// then the labels of all functions were numbered from one, like the
    /// functions whose addresses are taken, so a label compared equal to
    /// a function. The first program meets the two addresses through a
    /// nested function, the second through an object, and the third
    /// compares a label's address with its function's.
    #[test]
    fn labels_of_different_functions_have_different_addresses_on_wasm() {
        if !Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping wasm32: node is not on the path");
            return;
        }
        let nested = "static void *volatile saved;\n__attribute__((noinline, noclone)) static int \
                      f(void) {\n  __label__ a;\n  int g(void) {\n    __label__ b;\n    void \
                      *outer(void) { return &&a; }\n    saved = outer();\n    if (saved == &&b) \
                      return 1;\n    goto *&&b;\n  b:\n    return 0;\n  }\n  int r = g();\n  goto \
                      *saved;\na:\n  return r;\n}\nint main(void) { return f(); }\n";
        let plain =
            "static void *volatile saved;\n__attribute__((noinline)) static int f(void) { saved = \
             &&a; goto *saved; a: return 0; }\nstatic void *const table[] = { 0 };\nint \
             main(void) {\n  static void *const own[] = { &&b, &&c };\n  if (f() || saved == &&b \
             || saved == own[0] || saved == own[1] || own[0] == own[1])\n    return 1;\n  goto \
             *own[table[0] == 0];\nb:\n  return 2;\nc:\n  return own[1] - own[0] != &&c - \
             &&b;\n}\n";
        let function = "static void *(*volatile table[2])(void);\nstatic void *fa(void) { void \
                        *volatile p = &&a; goto *p; a: return p; }\nstatic void *fb(void) { void \
                        *volatile p = &&b; goto *p; b: return p; }\nstatic int object;\nint \
                        main(void) {\n  table[0] = fa;\n  table[1] = fb;\n  void *a = table[0](), \
                        *b = table[1]();\n  for (int i = 0; i < 2; i++)\n    if (a == (void \
                        *)table[i] || b == (void *)table[i])\n      return 1;\n  return !a || !b \
                        || a == b || a == (void *)&object || b == (void *)&object;\n}\n";
        let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/wasm/run.mjs");
        for (name, source) in [("nested", nested), ("plain", plain), ("function", function)] {
            let input = temporary("labels.c");
            std::fs::write(&input, source).unwrap();
            for mode in ["--opt=none", "--opt=bcc"] {
                let module = temporary("labels.wasm");
                let built = bcc(&[
                    GCC,
                    "--target=wasm32-wasip1",
                    mode,
                    input.to_str().unwrap(),
                    "-o",
                    module.to_str().unwrap(),
                ]);
                assert!(
                    built.status.success(),
                    "{name} {mode}: {}",
                    text(&built.stderr)
                );
                let run = run_native(
                    Command::new("node")
                        .arg("--no-warnings")
                        .arg(&runner)
                        .arg(&module),
                )
                .unwrap();
                assert_eq!(
                    run.status.code(),
                    Some(0),
                    "{name} {mode}: {}",
                    text(&run.stderr)
                );
                std::fs::remove_file(module).unwrap();
            }
            std::fs::remove_file(input).unwrap();
        }
    }

    /// What GCC rejects or leaves undefined. A label of a function around
    /// is visible only through `__label__`: without it `&&name` names a
    /// label of the nested function, as GCC's "label 'a' used but not
    /// defined" says. A `goto *` reaches labels of the function it is in
    /// only: GCC has no non-local computed goto (its code for one crashes),
    /// and the interpreter stops the program.
    #[test]
    fn outer_labels_need_a_declaration_and_a_local_goto() {
        let output = check(
            &[GCC],
            "int f(void) { void *get(void) { return &&a; } goto *get(); a: return 0; }\n",
        );
        assert!(!output.status.success());
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains("goto target label is not defined: `a`"),
            "{stderr}"
        );
        let jump = "int main(void) { __label__ out; void jump(void *p) { goto *p; } void \
                    *get(void) { return &&out; } jump(get()); return 1; out: return 0; }\n";
        for mode in ["--opt=none", "--opt=bcc"] {
            let output = check(&[GCC, "--interpret", mode], jump);
            assert_eq!(output.status.code(), Some(70), "{mode}");
            let stderr = text(&output.stderr);
            assert!(
                stderr.contains(
                    "computed goto to an address that is not a label of the executing function"
                ),
                "{mode}: {stderr}"
            );
        }
    }

    const STATEMENT_EXPRESSIONS: &str = concat!(
        "statement:2\n",
        "value:3\n",
        "uncalled:\n",
        "around:1354\n",
        "definition last:6\n",
        "conditional:1\n",
        "logical:02\n",
        "for:13113213\n",
        "break continue:02\n",
        "return:78\n",
        "sizeof:\n",
        "typeof:\n",
        "initializer:12\n",
        "argument:3\n",
        "nested:5\n",
        "label:6\n",
        "cleanup:21\n",
        "vla:33\n",
        "static:44\n",
        "compound literal:56\n",
        "97 1 1 7\n",
    );

    /// A nested function defined inside a statement expression runs only
    /// when it is called, and the block around it once, as GCC runs it:
    /// lowering once ran such a block whole and then its tail again.
    #[test]
    fn nested_definitions_in_statement_expressions_run_once() {
        if !linux_host() {
            eprintln!("skipping: the fixture runs on an x86-64 GNU/Linux host");
            return;
        }
        let source = fixture("nested_statement_expressions.c");
        prints_on_every_back_end(&source, STATEMENT_EXPRESSIONS);
        // The fixture takes no trampoline, so the WebAssembly back end
        // runs it too.
        if !Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping wasm32: node is not on the path");
            return;
        }
        let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/wasm/run.mjs");
        for mode in [&["-O0"][..], &["-O2"], &["--opt=bcc"]] {
            let module = temporary("nested.wasm");
            let built = bcc(&[
                &[
                    GCC,
                    "--target=wasm32-wasip1",
                    &source,
                    "-o",
                    module.to_str().unwrap(),
                ][..],
                mode,
            ]
            .concat());
            assert!(
                built.status.success(),
                "wasm32 {mode:?}: {}",
                text(&built.stderr)
            );
            let run = run_native(
                Command::new("node")
                    .arg("--no-warnings")
                    .arg(&runner)
                    .arg(&module),
            )
            .unwrap();
            assert_eq!(
                run.status.code(),
                Some(0),
                "wasm32 {mode:?}: {}",
                text(&run.stderr)
            );
            assert_eq!(text(&run.stdout), STATEMENT_EXPRESSIONS, "wasm32 {mode:?}");
            std::fs::remove_file(module).unwrap();
        }
    }

    /// The same through a trampoline, which only the x86-64 back ends make.
    #[test]
    fn trampolines_defined_in_statement_expressions_run_once() {
        if !linux_host() {
            eprintln!("skipping: the program runs on an x86-64 GNU/Linux host");
            return;
        }
        let input = temporary("trampoline.c");
        std::fs::write(
            &input,
            "#include <stdio.h>\nstatic int calls;\nstatic int apply(int (*f)(int), int v) { \
             calls++; return f(v); }\nint main(void) { int base = 10;\n  int r = ({ int t(int x) \
             { return x + base; } apply(t, 4); });\n  r += ({ int u(int x) { return x * base; } \
             int (*p)(int) = u; apply(p, 1) + apply(p, 2); });\n  printf(\"%d %d\\n\", r, \
             calls);\n  return 0;\n}\n",
        )
        .unwrap();
        prints_on_every_back_end(input.to_str().unwrap(), "44 3\n");
        std::fs::remove_file(input).unwrap();
    }

    /// `noinline`, `noipa` and `always_inline` bind a nested function as
    /// they bind any other: bcc's inliner keeps the calls of the first two,
    /// which once lost the attribute and expanded both calls, and the third
    /// is marked for LLVM's always-inliner, whose walk bcc repeats for the
    /// other back ends at -O0. GNU extension: GCC manual, "Common Function
    /// Attributes", `noinline`, `noipa`, `always_inline`.
    #[test]
    fn inline_attributes_bind_nested_functions() {
        for (attribute, calls, marker) in [
            ("", 0, None),
            ("noinline", 2, Some("noinline")),
            ("noipa", 2, Some("noinline")),
            ("always_inline", 0, Some("alwaysinline")),
        ] {
            let source = format!(
                "void *g(void *, void *);\nvoid *f(void) {{ __attribute__(({attribute})) void \
                 *where(void) {{ return __builtin_return_address(0); }} return g(where(), \
                 where()); }}\n"
            );
            let output = check(&[GCC, "--emit=ir", "--opt=bcc"], &source);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let module = text(&output.stdout);
            assert_eq!(
                module.matches("call @where.0(").count(),
                calls,
                "{attribute}\n{module}"
            );
            let declared = module
                .lines()
                .find(|line| line.starts_with("function @where.0("))
                .unwrap_or_default();
            let marked = ["noinline", "alwaysinline"]
                .into_iter()
                .find(|word| declared.split_whitespace().any(|w| w == *word));
            assert_eq!(marked, marker, "{attribute}\n{module}");
        }
        if !linux_host() {
            eprintln!("skipping: the program runs on an x86-64 GNU/Linux host");
            return;
        }
        // Not expanded, the nested function has a frame of its own at
        // every optimization level, as with GCC; expanded, it takes its
        // caller's at every level and on every back end, as GCC expands an
        // `always_inline` function at -O0 too.
        for (attribute, expected) in [
            ("noinline", "own frame\n"),
            ("always_inline", "parent frame\n"),
        ] {
            let input = temporary(&format!("{attribute}.c"));
            std::fs::write(
                &input,
                format!(
                    "#include <stdio.h>\nint main(void) {{\n  __attribute__(({attribute})) void \
                     *frame(void) {{ return __builtin_frame_address(0); }}\n  void *own = \
                     __builtin_frame_address(0);\n  puts(frame() != own ? \"own frame\" : \
                     \"parent frame\");\n  return 0;\n}}\n"
                ),
            )
            .unwrap();
            prints_on_every_back_end(input.to_str().unwrap(), expected);
            std::fs::remove_file(input).unwrap();
        }
    }

    /// A module whose trampolines run on the stack marks it executable, as
    /// GCC's does; one without keeps it non-executable.
    #[test]
    fn trampolines_mark_the_stack_executable() {
        let source = "int apply(int (*f)(void));\nint main(void) { int n = 3; int get(void) { \
                      return n; } return apply(get) != 3; }\n";
        let plain =
            "int main(void) { int n = 3; int get(void) { return n; } return get() != 3; }\n";
        for (program, executable) in [(source, true), (plain, false)] {
            for backend in ["--backend=llvm", "--backend=native"] {
                let assembly = check(
                    &[
                        GCC,
                        "--target=x86_64-unknown-linux-gnu",
                        backend,
                        "--emit=asm",
                    ],
                    program,
                );
                assert!(assembly.status.success(), "{}", text(&assembly.stderr));
                let marked = text(&assembly.stdout)
                    .lines()
                    .any(|line| line.contains(".note.GNU-stack") && line.contains("\"x\""));
                assert_eq!(marked, executable, "{backend}: {program}");
            }
        }
    }

    /// Only GCC has nested functions: Clang, TCC and `cl` each reject a
    /// definition in a block with their own message.
    #[test]
    fn other_identities_reject_nested_definitions() {
        for (identity, message) in [
            (
                "--compiler-identity=clang",
                "function definition is not allowed here",
            ),
            (
                "--compiler-identity=clang-cl",
                "function definition is not allowed here",
            ),
            ("--compiler-identity=tcc", "cannot use local functions"),
            (
                "--compiler-identity=msvc",
                "local function definitions are illegal",
            ),
        ] {
            let output = check(
                &[identity],
                "int main(void) { int f(void) { return 0; } return f(); }\n",
            );
            assert!(!output.status.success(), "{identity}");
            let stderr = text(&output.stderr);
            assert!(stderr.contains(message), "{identity}: {stderr}");
        }
    }

    /// A nested function's address is made at run time, so it is not an
    /// address constant, as GCC reports.
    #[test]
    fn a_nested_function_address_is_not_a_constant() {
        let output = check(
            &[GCC],
            "int f(int n) { int get(void) { return n; } static int (*p)(void) = get; return p(); \
             }\n",
        );
        assert!(!output.status.success());
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains("static-storage initializer requires a constant expression"),
            "{stderr}"
        );
    }

    /// Objects compiled apart link as GCC's driver links them: an object
    /// whose note asks for an executable stack gets one from LLD too,
    /// whether bcc or the host GCC built it.
    #[test]
    fn separately_compiled_objects_link_with_an_executable_stack() {
        if !linux_host() {
            eprintln!("skipping: ELF objects link and run on an x86-64 GNU/Linux host");
            return;
        }
        let main = temporary("main.c");
        let apply = temporary("apply.c");
        std::fs::write(
            &main,
            "#include <stdio.h>\nint apply(int (*f)(int), int v);\nint main(void) { int n = 40; \
             int add(int x) { return x + n; } printf(\"%d\\n\", apply(add, 2)); return 0; }\n",
        )
        .unwrap();
        std::fs::write(&apply, "int apply(int (*f)(int), int v) { return f(v); }\n").unwrap();
        let objects: Vec<PathBuf> = (0..3).map(|_| temporary("part.o")).collect();
        for (source, object, backend) in [
            (&main, &objects[0], "--backend=llvm"),
            (&apply, &objects[1], "--backend=native"),
        ] {
            let built = bcc(&[
                "--gcc-mode",
                "-Xbcc",
                backend,
                "-c",
                source.to_str().unwrap(),
                "-o",
                object.to_str().unwrap(),
            ]);
            assert!(built.status.success(), "{}", text(&built.stderr));
        }
        let mut sets = vec![[&objects[0], &objects[1]]];
        let gcc = Command::new("gcc")
            .args([
                "-c",
                main.to_str().unwrap(),
                "-o",
                objects[2].to_str().unwrap(),
            ])
            .output()
            .is_ok_and(|output| output.status.success());
        if gcc {
            sets.push([&objects[2], &objects[1]]);
        } else {
            eprintln!("skipping the GCC-built object: no host GCC");
        }
        for set in sets {
            let executable = temporary("linked.exe");
            let linked = bcc(&[
                "--gcc-mode",
                set[0].to_str().unwrap(),
                set[1].to_str().unwrap(),
                "-o",
                executable.to_str().unwrap(),
            ]);
            assert!(linked.status.success(), "{}", text(&linked.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(text(&run.stdout), "42\n");
            std::fs::remove_file(executable).unwrap();
        }
        for path in objects.iter().filter(|path| path.exists()) {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_file(main).unwrap();
        std::fs::remove_file(apply).unwrap();
    }

    /// A `goto` out of a nested function is refused on the targets whose
    /// `longjmp` cannot make it, rather than miscompiled.
    #[test]
    fn unimplemented_forms_are_refused() {
        let jump = "int main(void) { __label__ out; void f(void) { goto out; } f(); return 1; \
                    out: return 0; }\n";
        for target in ["--target=x86_64-w64-windows-gnu", "--target=wasm32-wasip1"] {
            let output = check(&[GCC, target, "--emit=ir"], jump);
            assert!(!output.status.success(), "{target}");
            let stderr = text(&output.stderr);
            assert!(
                stderr
                    .contains("a jump out of a nested function on Windows and WebAssembly targets"),
                "{target}: {stderr}"
            );
        }
        // MSVC's `__chkstk` clobbers the `%r10` the chain arrives in.
        let output = check(
            &[GCC, "--target=x86_64-pc-windows-msvc", "--emit=llvm"],
            "int main(void) { int n = 3; int get(void) { return n; } return get(); }\n",
        );
        assert!(!output.status.success());
        assert!(
            text(&output.stderr).contains("nested functions on x86_64-pc-windows-msvc"),
            "{}",
            text(&output.stderr)
        );
        // Windows enforces DEP, and a trampoline would run from a stack that
        // GCC's MinGW port makes executable through `__enable_execute_stack`.
        // A direct call needs no trampoline.
        let address = "__attribute__((noinline)) int apply(int (*f)(void)) { return f(); }\nint \
                       main(void) { int n = 3; int get(void) { return n; } return apply(get); }\n";
        for backend in ["--backend=llvm", "--backend=native"] {
            let output = check(
                &[
                    GCC,
                    "--target=x86_64-w64-windows-gnu",
                    backend,
                    "--emit=asm",
                ],
                address,
            );
            assert!(!output.status.success(), "{backend}");
            assert!(
                text(&output.stderr)
                    .contains("the address of a nested function on x86_64-w64-windows-gnu"),
                "{backend}: {}",
                text(&output.stderr)
            );
        }
        let output = check(
            &[GCC, "--target=x86_64-w64-windows-gnu", "--emit=asm"],
            "int main(void) { int n = 3; int get(void) { return n; } return get() - 3; }\n",
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let output = check(
            &[GCC, "--target=wasm32-wasip1", "--emit=asm"],
            "__attribute__((noinline)) int apply(int (*f)(void)) { return f(); }\nint main(void) \
             { int n = 3; int get(void) { return n; } return apply(get); }\n",
        );
        assert!(!output.status.success());
        assert!(
            text(&output.stderr).contains("the address of a nested function"),
            "{}",
            text(&output.stderr)
        );
    }

    /// Whether the host builds and runs x86-64 GNU/Linux executables, with
    /// a C library the fixture's headers come from.
    const fn linux_host() -> bool {
        cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        ))
    }

    /// The program at `source`, built as GCC builds it by the IR
    /// interpreter (unoptimized and with bcc's optimizer), LLVM at `-O0`
    /// and `-O2`, and the native back end, exits 0 and prints `expected`.
    fn prints_on_every_back_end(source: &str, expected: &str) {
        for mode in [
            &["--interpret", "--opt=none"][..],
            &["--interpret", "--opt=bcc"],
        ] {
            let output = bcc(&[&[GCC, source][..], mode].concat());
            assert_eq!(
                output.status.code(),
                Some(0),
                "{mode:?}: {}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stdout), expected, "{mode:?}");
        }
        for mode in [&["-O0"][..], &["-O2"], &["--backend=native"]] {
            let executable = temporary("nested.exe");
            let built =
                bcc(&[&[GCC, source, "-o", executable.to_str().unwrap()][..], mode].concat());
            assert!(built.status.success(), "{mode:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{mode:?}");
            assert_eq!(text(&run.stdout), expected, "{mode:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// The path of the program fixture `name`.
    fn fixture(name: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(name)
            .to_str()
            .unwrap()
            .to_owned()
    }

    /// `source` compiled with `flags`, its output on stdout.
    fn check(flags: &[&str], source: &str) -> Output {
        let input = temporary("check.c");
        std::fs::write(&input, source).unwrap();
        let output = bcc(&[flags, &[input.to_str().unwrap()]].concat());
        std::fs::remove_file(input).unwrap();
        output
    }

    fn bcc(args: &[&str]) -> Output {
        run_native(
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(args)
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE")
                .env_remove("CPATH")
                .env_remove("C_INCLUDE_PATH"),
        )
        .unwrap()
    }

    /// Output bytes as text, with Windows line ends made plain.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-nested-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
