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
    /// from one internal constant per label, whose relocation names the
    /// label, and the label's function lists it as a computed goto target
    /// although it takes no address itself. Nothing about it depends on
    /// the target, so MinGW and WebAssembly compile it too.
    #[test]
    fn an_outer_label_address_is_a_relocated_constant() {
        let output = check(&[GCC, "--emit=ir"], OUTER_LABELS);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let module = text(&output.stdout);
        for (name, label) in [(".label", "label0"), (".label.1", "label1")] {
            let global = format!(
                "global @{name} internal constant size 8, align 8 = bytes \"0000000000000000\" \
                 relocs [0: blockaddress(@pick, {label})]"
            );
            assert!(module.contains(&global), "{name}\n{module}");
        }
        assert_eq!(module.matches("blockaddress(").count(), 2, "{module}");
        assert_eq!(
            module.matches("global_addr @.label\n").count(),
            2,
            "{module}"
        );
        assert_eq!(
            module.matches("global_addr @.label.1\n").count(),
            1,
            "{module}"
        );
        assert!(!module.contains("block_addr"), "{module}");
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
    /// is marked for LLVM's always-inliner. Like an ordinary internal
    /// `always_inline` function, that one keeps its calls at -O0 on the
    /// native back end and the interpreter, so only `noinline` runs here.
    /// GNU extension: GCC manual, "Common Function Attributes", `noinline`,
    /// `noipa`, `always_inline`.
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
        // every optimization level, as with GCC.
        let input = temporary("noinline.c");
        std::fs::write(
            &input,
            "#include <stdio.h>\nint main(void) {\n  __attribute__((noinline)) void *frame(void) \
             { return __builtin_frame_address(0); }\n  void *own = __builtin_frame_address(0);\n  \
             puts(frame() != own ? \"own frame\" : \"parent frame\");\n  return 0;\n}\n",
        )
        .unwrap();
        prints_on_every_back_end(input.to_str().unwrap(), "own frame\n");
        std::fs::remove_file(input).unwrap();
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
