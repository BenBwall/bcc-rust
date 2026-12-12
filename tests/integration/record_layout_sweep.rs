//! A generated sweep of GNU records with a member of variable size in every
//! place a statement can hold one: each context (a statement, a declarator,
//! a `for` clause, a condition, a `case` label, an argument, a statement
//! expression, a nested function) wraps each operand form (evaluated,
//! `sizeof`, `_Alignof`, `typeof`, a cast, a compound literal, a skipped
//! operand, `_Generic`, `__builtin_choose_expr`, `offsetof`,
//! `__builtin_constant_p`, `_Static_assert`) around a record whose bound is
//! a call, a local, a parameter, a nested record or a `typeof` of variable
//! size.
//!
//! No program may stop the compiler with a panic or an internal error, on
//! the interpreter or in native code. Each program's expected result is in
//! `tests/fixtures/programs/record_layout_sweep.expected`: the output GCC
//! 13.3 prints at `-O0`, which bcc matches; a refusal by name, where bcc
//! cannot lay a record out when and as often as GCC does; a rejection,
//! where GCC rejects the program too; or bcc's own output, for the
//! differences `middle-end.md` records. With `BCC_RECORD_SWEEP_DUMP=<dir>`
//! the test writes the programs there, for comparing them with GCC again.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output, threads and temporary files."
)]
mod tests {
    use std::{
        collections::HashMap,
        path::{
            Path,
            PathBuf,
        },
        process::Command,
    };

    /// The record's bound.
    const BOUNDS: [(&str, &str); 5] = [
        ("call", "n()"),
        ("local", "k"),
        ("param", "p"),
        ("nested", "sizeof(struct { char b[n()]; })"),
        ("typeof", "sizeof(typeof(char[n()]))"),
    ];

    /// The operand around the record type, `@` standing for the bound;
    /// `_Static_assert` is a declaration the context places itself.
    const WRAPPERS: [(&str, &str); 15] = [
        ("evaluated", "sizeof(struct { char a[@]; })"),
        ("sizeof_ptr", "sizeof(struct { char a[@]; } *)"),
        ("alignof", "_Alignof(struct { char a[@]; })"),
        ("typeof", "sizeof(typeof(struct { char a[@]; } *))"),
        ("cast", "((struct { char a[@]; } *)0 != 0)"),
        ("compound", "((struct { char a[@]; } *){0} != 0)"),
        ("and0", "(0 && sizeof(struct { char a[@]; } *))"),
        ("or1", "(1 || sizeof(struct { char a[@]; } *))"),
        ("cond_else", "(1 ? 2 : sizeof(struct { char a[@]; } *))"),
        ("cond_then", "(0 ? sizeof(struct { char a[@]; } *) : 2)"),
        (
            "generic",
            "_Generic(0, int: 2, default: sizeof(struct { char a[@]; }))",
        ),
        (
            "choose",
            "__builtin_choose_expr(1, 2, sizeof(struct { char a[@]; }))",
        ),
        (
            "offsetof",
            "__builtin_offsetof(struct { char a[@]; char z; }, z)",
        ),
        (
            "constant_p",
            "__builtin_constant_p(sizeof(struct { char a[@]; }))",
        ),
        ("static_assert", ""),
    ];

    /// The statement around the operand, `$` standing for it, and whether
    /// it declares `k` itself (otherwise `k` is declared before it).
    const CONTEXTS: [(&str, &str, bool); 16] = [
        ("plain", "(void)($);", false),
        ("decl_init", "unsigned long v = $; (void)v;", false),
        (
            "second_decl",
            "int k = mark(\"first\") + 3, v = $; (void)v;",
            true,
        ),
        (
            "for_init",
            "for (int k = mark(\"init\") + 3, v = $; v < 0; v++) mark(\"body\");",
            true,
        ),
        (
            "for_cond",
            "for (int k = mark(\"init\") + 3; k < 4 && $; k++) mark(\"body\");",
            true,
        ),
        (
            "for_step",
            "for (int k = mark(\"init\") + 3; k < 5; k += 1 + 0 * (int)($)) mark(\"body\");",
            true,
        ),
        (
            "while",
            "{ int i = 0; while (i++ < 2 && $) mark(\"body\"); }",
            false,
        ),
        (
            "do",
            "{ int i = 0; do mark(\"body\"); while (i++ < 1 && $); }",
            false,
        ),
        ("if", "if ($) mark(\"then\");", false),
        ("switch", "switch ($) { default: mark(\"switch\"); }", false),
        ("return", "return 0 * (int)($);", false),
        (
            "case",
            "switch (2) { case $: mark(\"case\"); default: mark(\"default\"); }",
            false,
        ),
        ("argument", "(void)use($);", false),
        ("stmt_expr", "(void)({ unsigned long v = $; v; });", false),
        (
            "stmt_unevaluated",
            "(void)sizeof(({ unsigned long v = $; v; }));",
            false,
        ),
        (
            "nested_fn",
            "int h(void) { return (int)($); } (void)h();",
            false,
        ),
    ];

    const PRELUDE: &str = "int printf(const char *, ...);\nstatic int calls;\nstatic int n(void) \
                           { calls++; printf(\"bound\\n\"); return 3; }\nstatic int mark(const \
                           char *s) { printf(\"%s\\n\", s); return 0; }\nstatic int use(unsigned \
                           long x) { (void)x; return 0; }\n";

    /// Every program of the sweep, by name.
    fn programs() -> Vec<(String, String)> {
        let mut programs = Vec::new();
        for (context, template, declares_k) in CONTEXTS {
            for (wrapper, form) in WRAPPERS {
                for (bound_name, bound) in BOUNDS {
                    let statement = if wrapper == "static_assert" {
                        let assertion = format!(
                            "_Static_assert(sizeof(struct {{ char a[{bound}]; }} *) > 0, \"s\");"
                        );
                        match context {
                            | "plain" => assertion,
                            | "stmt_expr" => format!("(void)({{ {assertion} 0; }});"),
                            | "nested_fn" =>
                                format!("int h(void) {{ {assertion} return 0; }} (void)h();"),
                            | _ => continue,
                        }
                    } else {
                        template.replace('$', &form.replace('@', bound))
                    };
                    let before = if declares_k {
                        ""
                    } else {
                        "int k = 3; (void)k; "
                    };
                    programs.push((
                        format!("{context}-{wrapper}-{bound_name}"),
                        format!(
                            "{PRELUDE}static int g(int p) {{\n  (void)p; mark(\"start\"); \
                             {before}\n  {statement}\n  mark(\"end\");\n  return 0;\n}}\nint \
                             main(void) {{ g(3); printf(\"calls %d\\n\", calls); return 0; }}\n"
                        ),
                    ));
                }
            }
        }
        programs
    }

    /// What a program is expected to do (one fixture line).
    struct Expected {
        kind:   String,
        output: String,
    }

    fn expectations() -> HashMap<String, Expected> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/record_layout_sweep.expected");
        let text = std::fs::read_to_string(path).unwrap();
        text.lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let mut fields = line.splitn(3, '\t');
                let name = fields.next().unwrap().to_owned();
                let kind = fields.next().unwrap().to_owned();
                let output = match fields.next().unwrap_or("") {
                    | "" => String::new(),
                    | lines => lines.replace('|', "\n") + "\n",
                };
                (name, Expected { kind, output })
            })
            .collect()
    }

    #[test]
    fn records_of_variable_size_never_stop_the_compiler() {
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the sweep runs on an x86-64 Linux host");
            return;
        }
        let programs = programs();
        if let Ok(dump) = std::env::var("BCC_RECORD_SWEEP_DUMP") {
            std::fs::create_dir_all(&dump).unwrap();
            for (name, source) in &programs {
                std::fs::write(Path::new(&dump).join(format!("{name}.c")), source).unwrap();
            }
        }
        let expected = expectations();
        let directory = std::env::temp_dir().join(format!("bcc-sweep-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let workers = 4;
        let failures: Vec<String> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|worker| {
                    let programs = &programs;
                    let expected = &expected;
                    let directory = &directory;
                    scope.spawn(move || {
                        let mut failures = Vec::new();
                        for (name, source) in programs.iter().skip(worker).step_by(workers) {
                            if let Err(failure) = check(name, source, expected.get(name), directory)
                            {
                                failures.push(failure);
                            }
                        }
                        failures
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap())
                .collect()
        });
        drop(std::fs::remove_dir(&directory));
        assert!(
            failures.is_empty(),
            "{} of {} programs:\n{}",
            failures.len(),
            programs.len(),
            failures.join("\n")
        );
    }

    /// Runs one program on the interpreter and compiles it to a native
    /// object, checking both against what it is expected to do.
    fn check(
        name: &str,
        source: &str,
        expected: Option<&Expected>,
        directory: &Path,
    ) -> Result<(), String> {
        let expected = expected.ok_or_else(|| format!("{name}: missing from the fixture"))?;
        let input: PathBuf = directory.join(format!("{name}.c"));
        let object = directory.join(format!("{name}.o"));
        std::fs::write(&input, source).unwrap();
        let interpreted = bcc(&["--interpret", input.to_str().unwrap()]);
        let compiled = bcc(&[
            "--backend=native",
            "-c",
            input.to_str().unwrap(),
            "-o",
            object.to_str().unwrap(),
        ]);
        drop(std::fs::remove_file(&input));
        drop(std::fs::remove_file(&object));
        for (arm, output) in [("interpreter", &interpreted), ("native", &compiled)] {
            if output.2.contains("panicked") || output.2.contains("internal error") {
                return Err(format!("{name} ({arm}): {}", output.2));
            }
            if output.0.is_none() {
                return Err(format!("{name} ({arm}): killed by a signal: {}", output.2));
            }
        }
        let ran = interpreted.0 == Some(0);
        if compiled.0 == Some(0) && !ran && expected.kind != "rejected" {
            // The interpreter and native code share the front end and
            // lowering, so they accept and refuse alike.
            return Err(format!(
                "{name}: native code accepts what the interpreter refuses"
            ));
        }
        let fine = match expected.kind.as_str() {
            | "gcc" | "documented" => ran && interpreted.1 == expected.output,
            | "refused" =>
                !ran && interpreted
                    .2
                    .contains("a structure or union with a member of variable size"),
            | "rejected" => !ran,
            | kind => return Err(format!("{name}: unknown kind {kind}")),
        };
        if fine {
            Ok(())
        } else {
            Err(format!(
                "{name}: expected {} {:?}, got status {:?}, output {:?}, errors {:?}",
                expected.kind,
                expected.output,
                interpreted.0,
                interpreted.1,
                interpreted.2.lines().find(|line| line.contains("error"))
            ))
        }
    }

    /// The exit status, standard output and standard error of bcc under
    /// GCC's identity.
    fn bcc(args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--compiler-identity=gcc",
                "--target=x86_64-unknown-linux-gnu",
                "-w",
            ])
            .args(args)
            .env("NO_COLOR", "1")
            .env("RUST_BACKTRACE", "0")
            .env_remove("CLICOLOR_FORCE")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
            String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n"),
        )
    }
}
