//! `-Wimplicit-fallthrough` against the compilers bcc mimics: the bundled
//! Clang, and the host's GCC when it is the version the lowering was
//! measured on. Each case is the code between `case 1:` and `case 2:` of a
//! `switch`, so that only it decides what the second label says.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "The process harness owns source strings, flags, and captured output."
)]
mod tests {
    use std::{
        io::Write,
        path::PathBuf,
        process::{
            Command,
            Stdio,
        },
    };

    const DECLARATIONS: &str = "void g(int); int h(void); extern int c, d, *p, a[4]; extern \
                                struct { int m; } s; _Noreturn void die(void); void ab(void) \
                                __attribute__((noreturn)); void abort(void); void exit(int);\n";

    /// Cases neither compiler rejects, which one unit can hold together.
    const CASES: &[&str] = &[
        "g(1);",
        "g(1); break;",
        ";",
        "{}",
        "c = 1;",
        "c++;",
        "{ g(1); }",
        "{ g(1); { g(2); } }",
        "{ int y = 1; g(y); }",
        "return;",
        "goto out;",
        "die();",
        "ab();",
        "__builtin_unreachable();",
        "__builtin_trap();",
        "abort();",
        "exit(1);",
        "if (c) g(1);",
        "if (c) g(1); else g(2);",
        "if (c) return;",
        "if (c) return; else return;",
        "if (c) g(1); else return;",
        "if (c) return; else g(2);",
        "if (c) break;",
        "if (c) break; else break;",
        "if (c) g(1); else break;",
        "if (c) goto out;",
        "if (c) die();",
        "if (c) {}",
        "if (c) ; else g(2);",
        "if (c) {} else {}",
        "if (c) { g(1); } else { g(2); }",
        "if (c) { if (d) return; else return; } else return;",
        "if (c) { if (d) g(1); }",
        "if (c && d) g(1);",
        "if (c || d) return;",
        "if (c || d) g(1); else return;",
        "if (c && d) return; else g(1);",
        "if (c && d || h()) g(1);",
        "if (!c) g(1);",
        "if (c > 1) g(1);",
        "if ((c)) g(1);",
        "if (h()) g(1);",
        "if (0) g(1);",
        "if (1) g(1);",
        "if (0) g(1); else g(2);",
        "if (1) g(1); else g(2);",
        "if (1) return;",
        "if (0) return;",
        "if (1) return; else g(2);",
        "if (0) return; else g(2);",
        "if (0) g(1); else return;",
        "if (1) g(1); else return;",
        "if (1) {} else return;",
        "if (0) {} else return;",
        "if (0) {} else g(1);",
        "if (c) { g(1); } else if (d) { g(2); } else return;",
        "if (c) return; else if (d) return;",
        "while (c) g(1);",
        "while (c) { g(1); }",
        "while (c) return;",
        "while (c) { if (d) break; g(1); }",
        "while (1) g(1);",
        "while (1) { if (d) break; }",
        "while (1) { if (d) return; }",
        "while (0) g(1);",
        "while (0) return;",
        "for (;;) g(1);",
        "for (;;) { if (d) break; }",
        "for (;c;) g(1);",
        "for (;c;) return;",
        "for (;0;) g(1);",
        "for (int i = 0; i < 3; i++) g(i);",
        "for (c = 0; c < 3; c++) g(c);",
        "do { g(1); } while (c);",
        "do { g(1); } while (0);",
        "do { g(1); } while (1);",
        "do { return; } while (c);",
        "do { return; } while (0);",
        "do { break; } while (1);",
        "do { if (c) break; } while (1);",
        "do { if (c) continue; g(1); } while (0);",
        "switch (c) { case 1: return; }",
        "switch (c) { case 1: return; default: return; }",
        "switch (c) { case 1: return; default: break; }",
        "switch (c) { case 1: g(1); }",
        "switch (c) { case 1: g(1); break; }",
        "switch (c) { default: g(1); }",
        "switch (c) { case 1: break; default: return; }",
        "switch (c) { }",
        "switch (c) { case 1: g(1); case 2: g(2); }",
        "switch (c) { case 1: g(1); __attribute__((fallthrough)); case 2: g(2); }",
        "switch (c) { case 1: g(1); __attribute__((fallthrough)); default: break; }",
        "g(1); l1: ;",
        "g(1); goto l2; l2: ;",
        "goto l3; l3: ;",
        "return; l4: ;",
        "g(1); l5:",
        "return; l6:",
        "return; l7: g(1);",
        "g(1); l8: g(2);",
        "c ? g(1) : g(2);",
        "c && h();",
        "c || h();",
        "g(1), g(2);",
        "g(1), c = 2;",
        "c = h();",
        "c += 1;",
        "--c;",
        "(void)h();",
        "(g(1));",
        "*p = 1;",
        "a[1] = 2;",
        "s.m = 3;",
        "c = d = 1;",
        "c ? die() : g(2);",
        "c ? die() : die();",
        "({ g(1); });",
        "({ return; });",
        "__attribute__((fallthrough));",
        "g(1); __attribute__((fallthrough));",
        "g(1); __attribute__((__fallthrough__));",
        "g(1); [[fallthrough]];",
        "g(1); [[__fallthrough__]];",
        "g(1); [[gnu::fallthrough]];",
        "g(1); [[gnu::__fallthrough__]];",
        "{ g(1); __attribute__((fallthrough)); }",
        "{ g(1); __attribute__((fallthrough)); } ;",
        "{ g(1); __attribute__((fallthrough)); } {}",
        "{ int y = 1; g(y); __attribute__((fallthrough)); }",
        "if (c) { g(1); __attribute__((fallthrough)); }",
        "if (c) { g(1); __attribute__((fallthrough)); } else g(2);",
        "if (c) { g(1); __attribute__((fallthrough)); } else { g(2); \
         __attribute__((fallthrough)); }",
        "if (c) { __attribute__((fallthrough)); } else return;",
        "if (c) return; else { __attribute__((fallthrough)); }",
        "if (c) __attribute__((fallthrough));",
        "if (1) { __attribute__((fallthrough)); }",
        "g(1); __attribute__((fallthrough)); ;",
        "g(1); __attribute__((fallthrough)); {}",
        "g(1); __attribute__((fallthrough)); l10: ;",
        "return; __attribute__((fallthrough));",
        "break; g(1); __attribute__((fallthrough));",
        "g(1); break; case 3: break;",
        "g(1); case 3: break;",
        "g(1); case 3: case 4: break;",
        "g(1); case 3: return;",
        "g(1); case 3: goto out;",
        "g(1); case 3: while (c) g(3);",
        "g(1); case 3: ; break;",
        "g(1); case 3: { break; }",
        "g(1); default: break;",
        "if (c) { g(1); return; }",
        "if (c) { return; g(1); }",
        "{ g(1); return; }",
        "{ { return; } }",
        "g(1); {}",
        "g(1); if (c) {}",
        "h();",
        "static int y = 1;",
        "do { g(0); case 3: g(3); case 4: g(4); } while (--c);",
        "if (c) { case 3: g(3); } else { g(4); case 4: g(5); }",
        "{ g(1); { case 3: g(3); } case 4: g(4); }",
        "while (c) { g(1); break; case 3: g(3); }",
    ];

    /// Cases about a `fallthrough` statement in the wrong place, which
    /// Clang rejects, so each is a unit of its own.
    const PLACEMENT_CASES: &[&str] = &[
        "g(1); __attribute__((fallthrough)); g(2);",
        "g(1); __attribute__((fallthrough)); break;",
        "g(1); __attribute__((fallthrough)); __attribute__((fallthrough));",
        "g(1); __attribute__((fallthrough)); l9:",
        "while (c) { __attribute__((fallthrough)); }",
        "while (c) { g(1); __attribute__((fallthrough)); }",
        "do { __attribute__((fallthrough)); } while (c);",
        "do { __attribute__((fallthrough)); } while (0);",
        "for (;c;) { __attribute__((fallthrough)); }",
        "switch (c) { case 1: __attribute__((fallthrough)); }",
        "switch (c) { case 1: g(1); break; default: __attribute__((fallthrough)); }",
    ];

    /// The comments GCC reads at each level, which Clang ignores.
    const COMMENTS: &[&str] = &[
        "/* FALLTHRU */",
        "/* FALLTHROUGH */",
        "/*FALLTHRU*/",
        "/* fall through */",
        "/* fall-through */",
        "/* fallthrough */",
        "/* Fall Through */",
        "/* Fall through. */",
        "/* Falls through! */",
        "/* FALLS THROUGH */",
        "/* falls through */",
        "/* fall thru */",
        "/* Fallthru */",
        "/* FallThrough */",
        "/* fall Through */",
        "/* FALL through */",
        "/* Fall THROUGH */",
        "/* else fallthrough */",
        "/* Else, fall through */",
        "/* ELSE FALLTHRU */",
        "/* else, Fall through */",
        "/* Else Fallthrough */",
        "/* ELSE fallthrough */",
        "/* intentional fallthrough */",
        "/* intentionally fall through */",
        "/* Intentionally falls through. */",
        "/* INTENTIONALLY FALLTHRU */",
        "/* INTENTIONAL FALL-THROUGH */",
        "/* intentionaly fall through */",
        "/* FALLTHRU - on purpose */",
        "/* fall through -- see above */",
        "/* fallthrough. - * star */",
        "/* fall through to the next */",
        "/* this falls through */",
        "/* ...fallthrough... */",
        "/* !fallthru! */",
        "/*-fallthrough*/",
        "/* -fallthrough */",
        "/*@fallthrough@*/",
        "/*@fallthrough*/",
        "/*lint -fallthrough*/",
        "/*lint -fallthrough \t*/",
        "/* lint -fallthrough */",
        "/* no break */",
        "/* fallthough */",
        "/* fall  through */",
        "/* falls  through */",
        "/* fall\tthrough */",
        "/**/",
        "/* FALLTHRU */ /* why */",
        "/* why */ /* FALLTHRU */",
        "/* FALLTHRU */ ;",
        "/* FALLTHRU */ l11:",
        "/* FALLTHRU\n */",
        "// FALLTHRU\n",
        "// fall through\n",
        "//fallthrough\n",
        "// fall through - yes\n",
        "// not this\n",
        "/* FALLTHRU */\n#define UNRELATED 1\n",
        "/* FALLTHRU */\n\n\n",
    ];

    fn unit(cases: &[&str]) -> String {
        use std::fmt::Write as _;
        let mut source = String::from(DECLARATIONS);
        for (index, case) in cases.iter().enumerate() {
            writeln!(
                source,
                "void t{index}(int x) {{ switch (x) {{ case 1: {case}\n case 2: g(2); }} out:; }}"
            )
            .unwrap();
        }
        source
    }

    fn bcc(identity: &str, source: &str, flags: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .arg(format!("--compiler-identity={identity}"))
            .arg(format!("--diagnostic-format={identity}"))
            .args(flags)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap();
        normalized(&String::from_utf8_lossy(&output.stderr), "<input>")
    }

    fn reference(mut command: Command, source: &str, flags: &[&str]) -> String {
        let mut child = command
            .args(["-x", "c", "-"])
            .args(flags)
            .env("LC_ALL", "C")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        normalized(&String::from_utf8_lossy(&output.stderr), "<stdin>")
    }

    fn clang(source: &str, flags: &[&str]) -> String {
        let executable = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/llvm/bin")
            .join(format!("clang{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(executable);
        _ = command.arg("-fsyntax-only");
        reference(command, source, flags)
    }

    /// GCC 13, which the lowering bcc reproduces was read from; `None`
    /// where the host has another compiler or none.
    fn gcc() -> Option<Command> {
        let version = Command::new("gcc").arg("-dumpversion").output().ok()?;
        let major = String::from_utf8_lossy(&version.stdout)
            .trim()
            .split('.')
            .next()?
            .parse::<u32>()
            .ok()?;
        (major == 13).then(|| {
            let mut command = Command::new("gcc");
            _ = command.args(["-S", "-o", "/dev/null"]);
            command
        })
    }

    /// The diagnostics about falling through, one per line, as
    /// `line:column: severity: words`, after the name of the input, which
    /// each compiler spells its own way; another file's keep its name.
    fn normalized(stderr: &str, file: &str) -> String {
        let prefix = format!("{file}:");
        stderr
            .lines()
            .filter(|line| {
                [": warning: ", ": error: ", ": note: "]
                    .iter()
                    .any(|severity| line.contains(severity))
                    && (line.contains("fall") || line.contains("note: here"))
            })
            .map(|line| line.strip_prefix(&prefix).unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn labels_match_clang() {
        let source = unit(CASES);
        for flags in [&["-Wimplicit-fallthrough"][..], &[], &["-Wextra"]] {
            assert_eq!(
                bcc("clang", &source, flags),
                clang(&source, flags),
                "{flags:?}"
            );
        }
    }

    #[test]
    fn misplaced_statements_match_clang() {
        for case in PLACEMENT_CASES {
            let source = unit(&[case]);
            for flags in [&["-Wimplicit-fallthrough"][..], &[]] {
                assert_eq!(
                    bcc("clang", &source, flags),
                    clang(&source, flags),
                    "{case} {flags:?}"
                );
            }
        }
    }

    #[test]
    fn clang_reads_no_comment() {
        let cases: Vec<String> = COMMENTS.iter().map(|c| format!("g(1); {c}")).collect();
        let cases: Vec<&str> = cases.iter().map(String::as_str).collect();
        let source = unit(&cases);
        let flags = ["-Wimplicit-fallthrough"];
        assert_eq!(bcc("clang", &source, &flags), clang(&source, &flags));
    }

    #[test]
    fn labels_match_gcc() {
        let Some(_) = gcc() else {
            return;
        };
        let cases: Vec<&str> = CASES
            .iter()
            .chain(PLACEMENT_CASES)
            .copied()
            // GCC rejects a second statement left in place as it expands
            // the function, which the batch would stop at.
            .filter(|case| {
                !case.ends_with("__attribute__((fallthrough)); __attribute__((fallthrough));")
            })
            .collect();
        let source = unit(&cases);
        for flags in [
            &["-Wimplicit-fallthrough"][..],
            &[],
            &["-Wextra"],
            &["-Wextra", "-Wno-implicit-fallthrough"],
            &["-Wimplicit-fallthrough=0", "-Wextra"],
            &["-Werror=implicit-fallthrough"],
            &["-Wextra", "-Werror"],
            &["-Wextra", "-Wno-error=implicit-fallthrough", "-Werror"],
            &["-Werror=extra"],
            &["-Wextra", "-w"],
        ] {
            assert_eq!(
                bcc("gcc", &source, flags),
                reference(gcc().unwrap(), &source, flags),
                "{flags:?}"
            );
        }
    }

    #[test]
    fn comments_match_gcc_at_each_level() {
        let Some(_) = gcc() else {
            return;
        };
        let cases: Vec<String> = COMMENTS.iter().map(|c| format!("g(1); {c}")).collect();
        let cases: Vec<&str> = cases.iter().map(String::as_str).collect();
        let source = unit(&cases);
        for level in 0..=5 {
            let flag = format!("-Wimplicit-fallthrough={level}");
            assert_eq!(
                bcc("gcc", &source, &[&flag]),
                reference(gcc().unwrap(), &source, &[&flag]),
                "{flag}"
            );
        }
    }

    #[test]
    fn gcc_says_nothing_under_syntax_only() {
        let source = unit(&["g(1);"]);
        assert_eq!(
            bcc("gcc", &source, &["-Wimplicit-fallthrough", "-fsyntax-only"]),
            ""
        );
    }

    #[test]
    fn pragmas_and_system_headers_control_the_warning() {
        let source = "void g(int);\n#pragma GCC diagnostic ignored \
                      \"-Wimplicit-fallthrough\"\nvoid quiet(int x) { switch (x) { case 1: \
                      g(1);\n case 2: g(2); } }\n#pragma GCC diagnostic error \
                      \"-Wimplicit-fallthrough\"\nvoid loud(int x) { switch (x) { case 1: g(1);\n \
                      case 2: g(2); } }\n";
        let flags = ["-Wimplicit-fallthrough"];
        assert_eq!(bcc("clang", source, &flags), clang(source, &flags));
        if let Some(gcc) = gcc() {
            assert_eq!(bcc("gcc", source, &flags), reference(gcc, source, &flags));
        }
        let header = "# 1 \"sys.h\" 1 3\nvoid g(int);\nstatic inline void in_header(int x) { \
                      switch (x) { case 1: g(1);\n case 2: g(2); } }\n# 2 \"user.c\" 2\nvoid \
                      user(int x) { switch (x) { case 1: g(1);\n case 2: g(2); } }\n";
        assert_eq!(bcc("clang", header, &flags), clang(header, &flags));
        // GCC keeps the lines after this marker in the system header, so
        // only the header's own silence is compared.
        assert!(!bcc("gcc", header, &flags).contains("sys.h"));
    }
}
