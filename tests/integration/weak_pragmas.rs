//! `#pragma weak NAME = TARGET`: the weak alias each identity makes and the
//! diagnostics each gives, in its IR (every host), and programs whose calls
//! through the alias reach the target, or a strong definition elsewhere,
//! on every arm (x86-64 GNU/Linux hosts). Each expected answer is the
//! symbol table of Clang 23's or GCC's object (`readelf -s`).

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

    /// Where the alias is made, as each compiler's object says: the lines of
    /// bcc's IR each identity must print, or `None` where its compiler
    /// rejects the unit.
    #[test]
    fn each_identity_aliases_where_its_compiler_does() {
        const ALIAS: &str = "function @a() weak alias @b";
        const OBJECT: &str = "global @a weak size 4, align 4 alias @b";
        /// The IR lines a unit must print, or `None` for a rejected unit.
        type Lines = Option<&'static [&'static str]>;
        let cases: &[(&str, Lines, Lines)] = &[
            // Before and after the target's definition, functions and
            // objects, and a static target.
            (
                "void b(void) {}\n#pragma weak a = b\n",
                Some(&[ALIAS]),
                Some(&[ALIAS]),
            ),
            (
                "#pragma weak a = b\nvoid b(void) {}\n",
                Some(&[ALIAS]),
                Some(&[ALIAS]),
            ),
            (
                "int b = 1;\n#pragma weak a = b\n",
                Some(&[OBJECT]),
                Some(&[OBJECT]),
            ),
            (
                "#pragma weak a = b\nint b = 3;\n",
                Some(&[OBJECT]),
                Some(&[OBJECT]),
            ),
            (
                "static void b(void) {}\n#pragma weak a = b\n",
                Some(&[ALIAS, "function @b() internal"]),
                Some(&[ALIAS, "function @b() internal"]),
            ),
            // `NAME` declared before the pragma, and used.
            (
                "extern void a(void);\nvoid g(void) { a(); }\nvoid b(void) {}\n#pragma weak a = \
                 b\n",
                Some(&[ALIAS]),
                Some(&[ALIAS]),
            ),
            // Clang declares `NAME`, which code after the pragma calls, even
            // in the target's own body; GCC does not.
            (
                "int b(void) { return 1; }\n#pragma weak a = b\nint c(void) { return a(); }\n",
                Some(&["function @a() -> i32 weak alias @b"]),
                None,
            ),
            (
                "#pragma weak a = b\nvoid b(void) { a(); }\n",
                Some(&[ALIAS]),
                None,
            ),
            // A target only declared, or never: both refuse the alias.
            ("void b(void);\n#pragma weak a = b\n", None, None),
            // Clang emits the definition of `NAME` and no alias; GCC
            // refuses the pair.
            (
                "void a(void) {}\nvoid b(void) {}\n#pragma weak a = b\n",
                Some(&[]),
                None,
            ),
            (
                "void b(void) {}\n#pragma weak a = b\nvoid a(void) {}\n",
                None,
                None,
            ),
            // Clang replaces macros in both operands; GCC in neither.
            (
                "#define A a\n#define B b\nvoid b(void) {}\n#pragma weak A = B\n",
                Some(&[ALIAS]),
                None,
            ),
            // Inside a function body.
            (
                "void b(void) {}\nvoid g(void) {\n#pragma weak a = b\n}\n",
                Some(&[ALIAS]),
                Some(&[ALIAS]),
            ),
            // An alias of an alias: GCC makes it, Clang drops the pragma.
            (
                "void b(void) {}\n#pragma weak a = b\n#pragma weak c = a\n",
                Some(&[ALIAS]),
                Some(&[ALIAS, "function @c() weak alias @b"]),
            ),
            // Two aliases of one name: Clang keeps the first, GCC the last.
            (
                "void b(void) {}\nvoid c(void) {}\n#pragma weak a = b\n#pragma weak a = c\n",
                Some(&[ALIAS]),
                Some(&["function @a() weak alias @c"]),
            ),
            // Junk after the operands: Clang ignores the pragma, GCC warns
            // and carries it out.
            (
                "void b(void) {}\n#pragma weak a = b junk\n",
                Some(&[]),
                Some(&[ALIAS]),
            ),
            ("void b(void) {}\n#pragma weak a =\n", Some(&[]), Some(&[])),
            // `NAME` with a body neither emits: Clang's alias, a second
            // symbol of the name, is refused by name (it reached the IR
            // verifier with a body and an alias target); GCC refuses it.
            (
                "inline int a(void) { return 8; }\nint b(void) { return 9; }\n#pragma weak a = b\n",
                None,
                None,
            ),
            (
                "static int a(void) { return 8; }\nint b(void) { return 9; }\n#pragma weak a = b\n",
                None,
                None,
            ),
            (
                "static int a;\nint b = 9;\n#pragma weak a = b\n",
                None,
                None,
            ),
            // An assembler label on `NAME`: Clang's alias keeps the name,
            // which bcc refuses by name; GCC's takes the label.
            (
                "extern int a __asm__(\"alias\");\nint b = 9;\n#pragma weak a = b\n",
                None,
                Some(&["global @alias weak size 4, align 4 alias @b"]),
            ),
            // Clang's alias is a declaration of its own, with its own
            // visibility; GCC's takes the declaration's.
            (
                "extern int a __attribute__((visibility(\"hidden\")));\nint b = 1;\n#pragma weak \
                 a = b\n",
                Some(&[OBJECT]),
                Some(&["global @a weak size 4, align 4 hidden alias @b"]),
            ),
            // Clang: a use after the pragma of a `NAME` declared before it
            // finds both declarations.
            (
                "int a(void);\nint b(void) { return 1; }\n#pragma weak a = b\nint u(void) { \
                 return a(); }\n",
                None,
                Some(&["function @a() -> i32 weak alias @b"]),
            ),
            (
                "int b = 1;\nint u(void) { extern int a;\n#pragma weak a = b\nreturn a; }\n",
                None,
                Some(&[OBJECT]),
            ),
            // An alias of itself is a cycle under both.
            ("int a = 1;\n#pragma weak a = a\n", None, None),
            // Clang carries the pragma out where it reads it, or where
            // `TARGET` is declared, within a function body or a declaration
            // too, at a block-scope `TARGET` included; GCC declares nothing.
            (
                "int b(void) {\n#pragma weak a = b\nreturn a(); }\n",
                Some(&["function @a() -> i32 weak alias @b"]),
                None,
            ),
            (
                "#pragma weak a = b\nint u(int x) { extern int b(void); return x ? a() : b(); \
                 }\nint b(void) { return 7; }\n",
                Some(&["function @a() -> i32 weak alias @b"]),
                None,
            ),
            (
                "#pragma weak a = b\nint b = sizeof(a);\n",
                Some(&[OBJECT]),
                None,
            ),
            (
                "#pragma weak a = b\nint b = 7, *u = &a;\n",
                Some(&[OBJECT]),
                None,
            ),
            // A `TARGET` declared after the pragma as an alias itself:
            // Clang, carrying the pragma out at that declaration, makes an
            // alias of the alias (it skips one only where it reads the
            // pragma), as GCC does.
            (
                "#pragma weak a = b\nint c(void) { return 71; }\nint b(void) \
                 __attribute__((alias(\"c\")));\n",
                Some(&["function @a() -> i32 weak alias @c"]),
                Some(&["function @a() -> i32 weak alias @c"]),
            ),
            // Clang: a `NAME` declared without a prototype is set aside by
            // the alias's prototype, so a later call is no ambiguity.
            (
                "int foo();\nint __foo(void) { return 3; }\n#pragma weak foo = __foo\nint u(void) \
                 { return foo(); }\n",
                Some(&["function @foo() -> i32 weak alias @__foo"]),
                Some(&["function @foo(... noundef) -> i32 weak alias @__foo"]),
            ),
            // GCC resolves a chain written in either order when the name in
            // the middle is declared, as its alias then exists; it declares
            // one no declaration answers only after the unit, in the order
            // of the pragmas. Clang's pending `d = a` is answered by no
            // declaration an alias pragma made.
            (
                "int b(void) { return 71; }\n#pragma weak d = a\n#pragma weak a = b\n",
                Some(&["function @a() -> i32 weak alias @b"]),
                None,
            ),
            (
                "int a(void);\nint b(void) { return 71; }\n#pragma weak d = a\n#pragma weak a = \
                 b\n",
                Some(&[
                    "function @a() -> i32 weak alias @b",
                    "function @d() -> i32 weak alias @b",
                ]),
                Some(&[
                    "function @a() -> i32 weak alias @b",
                    "function @d() -> i32 weak alias @b",
                ]),
            ),
            // GCC ignores `alias` on a block-scope `NAME`, which stays weak
            // and undefined; Clang declares `NAME` at file scope.
            (
                "#pragma weak a = b\nint z(void) { extern int a(void); return a(); }\nint b(void) \
                 { return 71; }\n",
                Some(&["function @a() -> i32 weak alias @b"]),
                Some(&["function @a() -> i32 weak\n"]),
            ),
            // GCC names the alias by the pragma, not by the label of a
            // later declaration of `NAME`, which bcc refuses by name, as it
            // does Clang's second symbol beside a labelled `NAME`.
            (
                "#pragma weak foo = impl\nextern int foo(void) __asm__(\"bar\");\nint impl(void) \
                 { return 7; }\n",
                None,
                None,
            ),
            // GCC refuses a second alias pragma for a declared `NAME`;
            // Clang's second declaration yields to its first.
            (
                "int a(void);\nint b(void) { return 71; }\n#pragma weak a = b\n#pragma weak a = \
                 b\n",
                Some(&["function @a() -> i32 weak alias @b"]),
                None,
            ),
            // A body neither compiler emits is no definition to alias; bcc
            // refuses Clang's second symbol beside the `inline` `NAME`, even
            // from within the inline function's body that no code emits.
            (
                "#pragma weak a = b\ninline int a(void) { return 1; }\ninline int b(void) { \
                 return 71; }\n",
                None,
                None,
            ),
            // An alias of an `ifunc` is another indirect function, but
            // GCC's by a declared `NAME` is an ordinary function symbol at
            // the resolver's code, which bcc refuses by name.
            (
                "static int i(void) { return 71; }\nstatic int (*r(void))(void) { return i; \
                 }\nint b(void) __attribute__((ifunc(\"r\")));\n#pragma weak a = b\n",
                Some(&["function @a() -> i32 weak ifunc @r"]),
                Some(&["function @a() -> i32 weak ifunc @r"]),
            ),
            (
                "int a(void);\nstatic int i(void) { return 71; }\nstatic int (*r(void))(void) { \
                 return i; }\nint b(void) __attribute__((ifunc(\"r\")));\n#pragma weak a = b\n",
                Some(&["function @a() -> i32 weak ifunc @r"]),
                None,
            ),
            // Clang: a `static` `TARGET` after the pragma answers it not.
            (
                "#pragma weak a = b\nstatic int b(void) { return 1; }\nint u(void) { return a(); \
                 }\n",
                None,
                None,
            ),
            // A tentative definition after Clang's alias is the alias.
            (
                "int b = 9;\n#pragma weak a = b\nint a;\n",
                Some(&[OBJECT]),
                None,
            ),
        ];
        for &(source, clang, gcc) in cases {
            for (identity, expected) in [("clang", clang), ("gcc", gcc)] {
                let output = compile(&[&format!("--compiler-identity={identity}")], source);
                let ir = text(&output.stdout);
                match expected {
                    | None => assert_eq!(
                        output.status.code(),
                        Some(1),
                        "{identity}: {source}\n{ir}{}",
                        text(&output.stderr)
                    ),
                    | Some(lines) => {
                        assert_eq!(
                            output.status.code(),
                            Some(0),
                            "{identity}: {source}\n{}",
                            text(&output.stderr)
                        );
                        for line in lines {
                            assert!(ir.contains(line), "{identity}: {source}\n{line}\n{ir}");
                        }
                        if lines.is_empty() {
                            assert!(!ir.contains(" alias @"), "{identity}: {source}\n{ir}");
                        }
                    },
                }
            }
        }
    }

    /// Clang leaves strong an undefined function an external function's
    /// body referenced before `#pragma weak` (`U f`); GCC makes it weak
    /// (`w f`). A reference after the pragma, or from a static function's
    /// body, which Clang emits at the end of the unit, is weak under both.
    #[test]
    fn a_reference_before_the_pragma_stays_strong_under_clang() {
        for (source, clang_weak) in [
            (
                "extern void f(void);\nvoid g(void) { f(); }\n#pragma weak f\n",
                false,
            ),
            (
                "extern void f(void);\n#pragma weak f\nvoid g(void) { f(); }\n",
                true,
            ),
            (
                "extern void f(void);\nstatic void g(void) { f(); }\n#pragma weak f\nvoid \
                 (*p)(void) = g;\n",
                true,
            ),
            ("extern int v;\nint *p = &v;\n#pragma weak v\n", false),
            // A declaration only in a block before the pragma does not
            // answer it in Clang; one after it does.
            (
                "void g(void) { extern void f(void); f(); }\n#pragma weak f\n",
                false,
            ),
            (
                "#pragma weak f\nvoid g(void) { extern void f(void); f(); }\n",
                true,
            ),
            // Clang emits an external inline definition, and what `used`
            // retains, where it reads them.
            (
                "extern void f(void);\nextern inline void g(void) { f(); }\n#pragma weak f\n",
                false,
            ),
            (
                "extern void f(void);\n__attribute__((used)) static void g(void) { f(); \
                 }\n#pragma weak f\n",
                false,
            ),
            (
                "extern void f(void);\n__attribute__((used)) static void (*p)(void) = f;\n#pragma \
                 weak f\n",
                false,
            ),
            // A function's static object goes with the function.
            (
                "extern void f(void);\nvoid g(void) { static void (*p)(void) = f; (void)p; \
                 }\n#pragma weak f\n",
                false,
            ),
            // Clang's body follows a pragma within it.
            (
                "extern void f(void);\nvoid g(void) {\n#pragma weak f\n f(); }\n",
                true,
            ),
        ] {
            for (identity, weak) in [("clang", clang_weak), ("gcc", true)] {
                let output = compile(&[&format!("--compiler-identity={identity}"), "-w"], source);
                let ir = text(&output.stdout);
                assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
                let declared = ir
                    .lines()
                    .find(|line| line.starts_with("function @f(") || line.starts_with("global @v "))
                    .unwrap_or_else(|| panic!("{source}\n{ir}"));
                assert_eq!(
                    declared.contains(" weak"),
                    weak,
                    "{identity}: {source}\n{declared}"
                );
            }
        }
    }

    /// Clang's `weak identifier 'x' never declared`, after the unit and
    /// before its other reports there, at the name in the pragma: no option
    /// names it, so `-w`, `-Wno-everything` and a pragma ignoring
    /// `-Weverything` at that place silence it, `-Werror` makes it an error,
    /// and a system header holds it back. GCC has no such warning.
    #[test]
    fn clang_warns_of_a_weak_name_never_declared() {
        let warning = "weak identifier 'x' never declared";
        for (source, args, clang) in [
            (
                "#pragma weak x\nint q;\n",
                &[][..],
                Some("<input>:1:14: warning: "),
            ),
            (
                "#pragma weak x\nint q;\n",
                &["-Werror"],
                Some("<input>:1:14: error: "),
            ),
            ("#pragma weak x\nint q;\n", &["-w"], None),
            ("#pragma weak x\nint q;\n", &["-Wno-everything"], None),
            (
                "#pragma clang diagnostic ignored \"-Weverything\"\n#pragma weak x\nint q;\n",
                &[],
                None,
            ),
            (
                "# 1 \"h.h\" 1 3\n#pragma weak x\n# 2 \"u.c\" 2\nint q;\n",
                &[],
                None,
            ),
            // The alias form names `TARGET`.
            (
                "#pragma weak y = x\nint q;\n",
                &[],
                Some("<input>:1:14: warning: "),
            ),
            // A declaration after the pragma answers it; a static one does
            // not.
            ("#pragma weak x\nint x;\n", &[], None),
            (
                "#pragma weak x\nstatic int x;\nint *p = &x;\n",
                &[],
                Some("<input>:1:14: warning: "),
            ),
            ("int x;\n#pragma weak x\n", &[], None),
            // Only a later declaration answers it, a block-scope one too.
            (
                "void g(void) { extern int x; (void)x; }\n#pragma weak x\n",
                &[],
                Some("<input>:2:14: warning: "),
            ),
            // A name an alias pragma declared answers no pragma.
            (
                "int b = 2;\n#pragma weak y = x\n#pragma weak x = b\n",
                &[],
                Some("<input>:2:14: warning: "),
            ),
        ] {
            for identity in ["clang", "gcc"] {
                let mut all = vec![TARGET, "--diagnostic-format=clang", "-fsyntax-only"];
                let flag = format!("--compiler-identity={identity}");
                all.push(&flag);
                all.extend_from_slice(args);
                all.extend(["--input", source]);
                let output = bcc(&all);
                let stderr = text(&output.stderr);
                let expected = clang.filter(|_| identity == "clang");
                // GCC refuses an alias of a name never declared.
                if identity == "gcc" && source.contains("weak y = x") {
                    assert!(!stderr.contains(warning), "{stderr}");
                    assert_eq!(output.status.code(), Some(1), "{stderr}");
                    continue;
                }
                match expected {
                    | Some(prefix) => {
                        assert!(
                            stderr.contains(&format!("{prefix}{warning}")),
                            "{identity} {args:?}: {source}\n{stderr}"
                        );
                        let error = args.contains(&"-Werror");
                        assert_eq!(output.status.code(), Some(i32::from(error)), "{stderr}");
                    },
                    | None => {
                        assert!(
                            !stderr.contains(warning),
                            "{identity} {args:?}: {source}\n{stderr}"
                        );
                        assert_eq!(output.status.code(), Some(0), "{stderr}");
                    },
                }
            }
        }
    }

    /// Clang reports the names no declaration answered in the order it read
    /// their first pragmas, the alias form's `TARGET` included, and a fatal
    /// one without the `-Werror` an error names.
    #[test]
    fn clang_orders_its_weak_warnings_by_pragma() {
        let source = "#pragma weak alpha_alias = alpha\n#pragma weak beta\n#pragma weak \
                      alpha_alias2 = alpha\nint x;\n";
        let run = |args: &[&str]| {
            let mut all = vec![
                TARGET,
                "--compiler-identity=clang",
                "--diagnostic-format=clang",
                "-fsyntax-only",
            ];
            all.extend_from_slice(args);
            all.extend(["--input", source]);
            bcc(&all)
        };
        let output = run(&[]);
        let places: Vec<String> = text(&output.stderr)
            .lines()
            .filter(|line| line.contains("never declared"))
            .map(|line| line.split(": warning").next().unwrap().to_owned())
            .collect();
        assert_eq!(places, ["<input>:1:14", "<input>:3:14", "<input>:2:14"]);
        let output = run(&["-Werror", "-Wfatal-errors"]);
        let stderr = text(&output.stderr);
        assert!(
            stderr
                .starts_with("<input>:1:14: fatal error: weak identifier 'alpha' never declared\n"),
            "{stderr}"
        );
        assert_eq!(output.status.code(), Some(1));
    }

    /// GCC's implicit declaration of `NAME` (gnu89) is a file-scope one,
    /// which the pending pragma makes the alias, as a block-scope `extern`
    /// declaration after the pragma is not.
    #[test]
    fn gcc_aliases_an_implicit_declaration() {
        let output = compile(
            &["--compiler-identity=gcc", "-std=gnu89", "-w"],
            "#pragma weak a = b\nint u(void) { return a(); }\nint b(void) { return 7; }\n",
        );
        let ir = text(&output.stdout);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert!(ir.contains("weak alias @b"), "{ir}");
    }

    /// Clang's code generator reports an alias pragma naming itself, so
    /// `-fsyntax-only` does not.
    #[test]
    fn clang_reports_a_cycle_where_it_generates_code() {
        for (args, status) in [(&["-fsyntax-only"][..], 0), (&["--emit=ir"], 1)] {
            let mut all = vec![TARGET, "--compiler-identity=clang", "-ffreestanding"];
            all.extend_from_slice(args);
            all.extend(["--input", "int a = 1;\n#pragma weak a = a\n"]);
            let output = bcc(&all);
            assert_eq!(
                output.status.code(),
                Some(status),
                "{args:?}: {}",
                text(&output.stderr)
            );
        }
    }

    /// Clang's `-Wmalformed-warning-check`: `__has_warning` given something
    /// other than `-W` and a name, at its first string, in a directive or in
    /// code; an unknown `-W` option answers 0 silently.
    #[test]
    fn clang_warns_of_a_malformed_warning_check() {
        let words = "__has_warning expected option name (e.g. \"-Wundef\")";
        for (source, args, expected) in [
            (
                "#if __has_warning(\"foo\")\n#endif\nint q;\n",
                &[][..],
                Some("1:19: warning"),
            ),
            (
                "#if __has_warning(\"-W\")\n#endif\nint q;\n",
                &[],
                Some("1:19: warning"),
            ),
            (
                "int q = __has_warning(\"bar\");\n",
                &[],
                Some("1:23: warning"),
            ),
            ("#if __has_warning(\"-Wfoo\")\n#endif\nint q;\n", &[], None),
            (
                "#if __has_warning(\"-\" \"Wundef\")\n#endif\nint q;\n",
                &[],
                None,
            ),
            (
                "#if __has_warning(\"foo\")\n#endif\nint q;\n",
                &["-Wno-malformed-warning-check"],
                None,
            ),
            (
                "#if __has_warning(\"foo\")\n#endif\nint q;\n",
                &["-Werror"],
                Some("1:19: error"),
            ),
        ] {
            let mut all = vec![
                TARGET,
                "--compiler-identity=clang",
                "--diagnostic-format=clang",
                "-fsyntax-only",
            ];
            all.extend_from_slice(args);
            all.extend(["--input", source]);
            let output = bcc(&all);
            let stderr = text(&output.stderr);
            match expected {
                | Some(place) => {
                    let error = place.ends_with("error");
                    let option = if error {
                        "-Werror,-Wmalformed-warning-check"
                    } else {
                        "-Wmalformed-warning-check"
                    };
                    assert!(
                        stderr.contains(&format!("<input>:{place}: {words} [{option}]")),
                        "{args:?}: {source}\n{stderr}"
                    );
                    assert_eq!(output.status.code(), Some(i32::from(error)), "{stderr}");
                },
                | None => {
                    assert!(!stderr.contains(words), "{args:?}: {source}\n{stderr}");
                    assert_eq!(output.status.code(), Some(0), "{stderr}");
                },
            }
        }
    }

    /// A program calls through weak aliases of a function and an object,
    /// which reach their targets, and through the same aliases while another
    /// unit defines strong ones, which win the link, on each back end and
    /// in the interpreter.
    #[test]
    fn weak_aliases_link_and_run_on_every_arm() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            eprintln!("skipping: links and runs x86-64 GNU/Linux programs");
            return;
        }
        // The declarations follow the pragmas: before them, Clang's uses
        // would be ambiguous.
        let program = "#include <stdio.h>\nint b(void) { return 42; }\nint v = 7;\n#pragma weak a \
                       = b\n#pragma weak w = v\nint a(void);\nextern int w;\nint main(void) { \
                       printf(\"%d %d\\n\", a(), w); return 0; }\n";
        let strong = "int a(void) { return 5; }\nint w = 9;\n";
        let source = temporary("alias.c");
        std::fs::write(&source, program).unwrap();
        let other = temporary("strong.c");
        std::fs::write(&other, strong).unwrap();
        let (source, other) = (source.to_str().unwrap(), other.to_str().unwrap());
        for identity in ["clang", "gcc"] {
            let identity = format!("--compiler-identity={identity}");
            for arm in [
                &[][..],
                &["--opt=bcc"],
                &["--backend=native"],
                &["--backend=native", "--native-object"],
            ] {
                for (inputs, expected) in [(&[source][..], "42 7\n"), (&[source, other], "5 9\n")] {
                    let executable = temporary("alias.exe");
                    let executable = executable.to_str().unwrap();
                    let mut args = vec![identity.as_str(), "-o", executable];
                    args.extend_from_slice(arm);
                    args.extend_from_slice(inputs);
                    let output = bcc(&args);
                    assert_eq!(
                        output.status.code(),
                        Some(0),
                        "{identity} {arm:?}: {}",
                        text(&output.stderr)
                    );
                    let run = run_native(&mut Command::new(executable)).unwrap();
                    assert_eq!(text(&run.stdout), expected, "{identity} {arm:?} {inputs:?}");
                    std::fs::remove_file(executable).unwrap();
                }
            }
            let output = bcc(&[identity.as_str(), "--interpret", source]);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            assert_eq!(text(&output.stdout), "42 7\n");
        }
        std::fs::remove_file(source).unwrap();
        std::fs::remove_file(other).unwrap();
    }

    /// A by-name refusal points at its pragma and says why, even when a use
    /// of `NAME` follows. GCC names its alias by the pragma and keeps a
    /// labelled block-scope declaration of `NAME` apart (weak `foo` at
    /// `impl`, strong undefined `bar`). Clang's file-scope declaration of
    /// `NAME`, which bcc refuses beside a block-scope one of another
    /// storage duration, still declares `NAME` for a later use.
    #[test]
    fn a_refusal_names_its_pragma_and_reason() {
        const LABEL: &str = "whose assembler label the compiler keeps apart from the alias";
        const SECOND: &str = "where the compiler makes a second symbol of NAME";
        for (identity, source, place, words) in [
            (
                "gcc",
                "#pragma weak foo = impl\nint impl(void) { return 7; }\nint u(void) { extern int \
                 foo(void) __asm__(\"bar\"); return foo(); }\n",
                "unit.c:1:14",
                LABEL,
            ),
            (
                "gcc",
                "int u(void) { extern int foo(void) __asm__(\"bar\"); return foo(); }\nint \
                 impl(void) { return 7; }\n#pragma weak foo = impl\n",
                "unit.c:3:14",
                LABEL,
            ),
            (
                "gcc",
                "#pragma weak foo = impl\nextern int foo(void) __asm__(\"bar\");\nint impl(void) \
                 { return 7; }\n",
                "unit.c:1:14",
                LABEL,
            ),
            (
                "clang",
                "#pragma weak foo = impl\nint impl(void) { return 7; }\nint u(void) { extern int \
                 foo(void) __asm__(\"bar\"); return foo(); }\n",
                "unit.c:1:14",
                LABEL,
            ),
            (
                "clang",
                "int *z(void) { extern int a; return &a; }\n_Thread_local int b = 71;\n#pragma \
                 weak a = b\nint *u(void) { return &a; }\n",
                "unit.c:3:14",
                SECOND,
            ),
        ] {
            let output = compile(&[&format!("--compiler-identity={identity}")], source);
            let stderr = text(&output.stderr);
            assert_eq!(
                output.status.code(),
                Some(1),
                "{identity}: {source}\n{stderr}"
            );
            assert!(
                stderr.contains(words) && stderr.contains(place),
                "{identity}: {source}\n{stderr}"
            );
            assert!(
                !stderr.contains("no visible declaration"),
                "{identity}: {source}\n{stderr}"
            );
        }
    }

    /// Lowers `source` for x86-64 Linux with `args`, freestanding, printing
    /// its IR.
    fn compile(args: &[&str], source: &str) -> Output {
        let path = temporary("unit.c");
        std::fs::write(&path, source).unwrap();
        let mut all = vec![TARGET, "-ffreestanding", "--emit=ir"];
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
            "bcc-weak-pragmas-{}-{n}-{name}",
            std::process::id()
        ))
    }
}
