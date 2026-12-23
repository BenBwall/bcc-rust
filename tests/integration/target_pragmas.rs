//! The pragmas that give functions a `target`: GCC's `#pragma GCC target`
//! with `push_options`, `pop_options` and `reset_options`, and Clang's
//! `#pragma clang attribute push(__attribute__((target(...))), apply_to =
//! function)`, measured from GCC 14.2 and Clang 23: the functions declared
//! in a region get its features, at the region's edges too; GCC's pragma
//! changes the feature macros and Clang's does not; each compiler's words
//! for what it refuses. Compile only, for an explicit target and without
//! a C library's headers.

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
        fs,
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

    static NEXT: AtomicU32 = AtomicU32::new(0);

    fn bcc(args: &[&str], text: &str) -> Output {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path: PathBuf = std::env::temp_dir().join(format!(
            "bcc-target-pragmas-{}-{number}.c",
            std::process::id()
        ));
        fs::write(&path, text).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["--target=x86_64-unknown-linux-gnu", "-ferror-limit=0"])
            .args(args)
            .arg(&path)
            .env("NO_COLOR", "1")
            .output()
            .expect("the bcc-rust test binary must run");
        fs::remove_file(path).unwrap();
        output
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    fn stdout(output: &Output) -> String {
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// GCC 14 warns where a pragma defines a feature macro the program
    /// defined otherwise than `1`, and replaces it; one defined as `1` is no
    /// change, and one the pragma turns off goes silently.
    #[test]
    fn gcc_pragmas_warn_where_they_redefine_a_program_macro() {
        let program = "#define __AVX2__ 7\n#pragma GCC target(\"avx2\")\nint x = \
                       __AVX2__;\n#define __SSE4_2__ 1\n#pragma GCC target(\"sse4.2\")\n#pragma \
                       GCC push_options\n#undef __AVX2__\n#define __AVX2__ 3\n#pragma GCC \
                       target(\"no-avx2\")\n#ifdef __AVX2__\nint still;\n#endif\n";
        let output = bcc(&["--compiler-identity=gcc", "-E"], program);
        let text = stderr(&output);
        assert_eq!(text.matches("redefined").count(), 1, "{text}");
        assert!(text.contains("__AVX2__"), "{text}");
        let text = stdout(&output);
        assert!(text.contains("int x = 1;"), "{text}");
        assert!(!text.contains("still"), "{text}");
    }

    /// The objects of the LLVM IR in `output`, by name.
    fn globals(output: &Output) -> String {
        stdout(output)
            .lines()
            .filter_map(|line| line.strip_prefix('@'))
            .filter_map(|line| line.split(' ').next())
            .fold(String::new(), |mut names, name| {
                names.push_str(name);
                names.push(' ');
                names
            })
    }

    /// GCC 14: `#pragma GCC optimize` reads its list as GCC does, the last
    /// level winning, and redefines `__OPTIMIZE__` and `__OPTIMIZE_SIZE__`
    /// for it until `pop_options` or `reset_options`, when it compiles; an
    /// option the functions may rely on is refused by name, and one GCC
    /// itself ignores gets GCC's warning.
    #[test]
    fn gcc_optimize_pragmas_follow_the_level() {
        let program = "#pragma GCC push_options\n#pragma GCC optimize(\"O0\")\n#ifdef \
                       __OPTIMIZE__\nint a2 = 1;\n#endif\n#pragma GCC pop_options\n#ifdef \
                       __OPTIMIZE__\nint a4 = 1;\n#endif\n#pragma GCC optimize(\"Os\")\n#ifdef \
                       __OPTIMIZE_SIZE__\nint a5 = 1;\n#endif\n#pragma GCC reset_options\n#ifdef \
                       __OPTIMIZE_SIZE__\nint a6 = 1;\n#endif\n#pragma GCC \
                       optimize(\"O0,O3\")\n#ifdef __OPTIMIZE__\nint a7 = \
                       1;\n#endif\n__attribute__((optimize(\"3\"), optimize(\"unroll-loops\"))) \
                       int f(void) { return 7; }\n";
        let output = bcc(&["--compiler-identity=gcc", "-O2", "--emit=llvm"], program);
        assert!(output.status.success(), "{}", stderr(&output));
        let names = globals(&output);
        for (name, wanted) in [
            ("a2", false),
            ("a4", true),
            ("a5", true),
            ("a6", false),
            ("a7", true),
        ] {
            assert_eq!(
                names.contains(&format!("{name} ")),
                wanted,
                "{name}\n{names}"
            );
        }
        // GCC's `-E` runs no pragma handler and leaves the macros alone.
        let output = bcc(
            &["--compiler-identity=gcc", "-E"],
            "#pragma GCC optimize(\"Ofast\")\n#ifdef __FAST_MATH__\nint fast;\n#endif\n",
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(
            !stdout(&output).contains("int fast;"),
            "{}",
            stdout(&output)
        );
        let output = bcc(
            &["--compiler-identity=gcc", "-O2", "--emit=ir"],
            "#pragma GCC optimize(\"wrapv\")\nint f(int x) { return x + 1 > x; }\n",
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            stderr(&output).contains("bcc does not implement '#pragma GCC optimize' with 'wrapv'"),
            "{}",
            stderr(&output)
        );
    }

    /// GCC 14 ignores every option of an `optimize` list that is no
    /// optimization option, with "bad option" at the pragma (`-Wpragmas`)
    /// and again at each function declared after it (`-Wattributes`), and
    /// at the attribute: bcc does the same, where it refused
    /// `no-strict-overflow` and `-m` options before.
    #[test]
    fn options_gcc_ignores_get_its_warning_at_each_occurrence() {
        let gcc = ["--compiler-identity=gcc", "--emit=llvm"];
        let output = bcc(
            &gcc,
            "#pragma GCC optimize(\"no-strict-overflow\")\ndouble f(double x, double y) { return \
             x * y; }\nint g(void);\n",
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let text = stderr(&output);
        assert_eq!(
            text.matches("bad option '-fno-strict-overflow' to pragma 'optimize' [-Wpragmas]")
                .count(),
            1,
            "{text}"
        );
        assert_eq!(
            text.matches("bad option '-fno-strict-overflow' to attribute 'optimize'")
                .count(),
            2,
            "{text}"
        );
        for (attribute, spelled) in [
            ("no-strict-overflow", "-fno-strict-overflow"),
            ("-mavx2", "-mavx2"),
            ("no-builtin", "-fno-builtin"),
            ("trivial-auto-var-init", "-ftrivial-auto-var-init"),
        ] {
            let output = bcc(
                &gcc,
                &format!(
                    "__attribute__((optimize(\"{attribute}\"))) double f(double x) {{ return x; \
                     }}\n"
                ),
            );
            assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
            assert!(
                stderr(&output).contains(&format!(
                    "bad option '{spelled}' to attribute 'optimize' [-Wattributes]"
                )),
                "{}",
                stderr(&output)
            );
        }
        let output = bcc(
            &["--compiler-identity=gcc", "-fsyntax-only"],
            "__attribute__((optimize(\"rtti\"))) int f(void) { return 0; }\n",
        );
        assert!(
            stderr(&output)
                .contains("command-line option '-frtti' is valid for C++/D/ObjC++ but not for C"),
            "{}",
            stderr(&output)
        );
        // Clang knows no `optimize` attribute.
        let output = bcc(
            &[
                "--compiler-identity=clang",
                "-Werror=unknown-attributes",
                "-fsyntax-only",
            ],
            "__attribute__((optimize(\"fast-math\"))) int f(void) { return 7; }\n",
        );
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("optimize") && stderr(&output).contains("unknown-attributes"),
            "{}",
            stderr(&output)
        );
    }

    /// An `optimize` option whose effect a program can observe, in its
    /// results, its layout or its object, is refused by name unless the
    /// command line gives it; protection bcc gives per function is honored
    /// through the function's attributes.
    #[test]
    fn observable_optimize_options_are_honored_or_refused() {
        let gcc = ["--compiler-identity=gcc", "--emit=llvm"];
        for option in [
            "pack-struct",
            "short-enums",
            "strict-volatile-bitfields",
            "stack-protector-all",
            "patchable-function-entry=5",
            "trivial-auto-var-init=zero",
        ] {
            for program in [
                format!(
                    "__attribute__((optimize(\"{option}\"))) int f(void) {{ struct s {{ char c; \
                     int i; }} v = {{ 0 }}; return (int)sizeof v + v.i; }}\n"
                ),
                format!("#pragma GCC optimize(\"{option}\")\nint f(void) {{ return 0; }}\n"),
            ] {
                let output = bcc(&gcc, &program);
                assert_eq!(output.status.code(), Some(1), "{program}");
                assert!(
                    stderr(&output).contains(&format!("with '{option}'")),
                    "{program}: {}",
                    stderr(&output)
                );
            }
        }
        // Optimized code keeps no frame pointer unless asked to.
        let output = bcc(
            &["--compiler-identity=gcc", "-O2", "--emit=llvm"],
            "__attribute__((optimize(\"no-omit-frame-pointer\"))) int f(void) { return 0; }\n",
        );
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        // Asked for what the command line gives, they change nothing.
        let output = bcc(
            &["--compiler-identity=gcc", "-fshort-enums", "--emit=llvm"],
            "__attribute__((optimize(\"short-enums\"))) int f(void) { return 0; }\n",
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        // A guard where the command line protects some functions, none
        // where it protects all, and the alignment asked for.
        let output = bcc(
            &[
                "--compiler-identity=gcc",
                "-fstack-protector",
                "--emit=llvm",
            ],
            "__attribute__((optimize(\"stack-protector-all\"))) int f(void) { return 1; }\n",
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert!(stdout(&output).contains("sspreq"), "{}", stdout(&output));
        let output = bcc(
            &[
                "--compiler-identity=gcc",
                "-fstack-protector-all",
                "--emit=llvm",
            ],
            "__attribute__((optimize(\"no-stack-protector\"))) int f(void) { return 1; }\nint \
             g(void) { return 2; }\n",
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let text = stdout(&output);
        let f = text
            .lines()
            .find(|line| line.contains("@f("))
            .unwrap_or_default();
        let g = text
            .lines()
            .find(|line| line.contains("@g("))
            .unwrap_or_default();
        assert!(
            !f.contains("ssp") && text.contains("sspreq"),
            "{f}\n{g}\n{text}"
        );
        let output = bcc(
            &["--compiler-identity=gcc", "-O2", "--emit=llvm"],
            "__attribute__((optimize(\"align-functions=32\"))) int f(void) { return 1; }\n",
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert!(stdout(&output).contains("align 32"), "{}", stdout(&output));
    }

    /// An `optimize` option that only permits more than the command line
    /// (`Ofast`, `fast-math`, `no-math-errno`) is accepted and ignored under
    /// GCC's identity, with one warning per unit and severity: compiling
    /// the function with strict semantics is one of the executions it
    /// allows, so its code is the code without the attribute. One that asks
    /// for more than the command line gives is refused by name, whichever
    /// side the command line leaves it on.
    #[test]
    fn gcc_optimize_ignores_what_only_relaxes() {
        let gcc = [
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
        ];
        let ir = |attribute: &str, options: &[&str]| {
            let program =
                format!("{attribute} double f(double x, double y) {{ return x * y + x / y; }}\n");
            let mut args = gcc.to_vec();
            args.extend_from_slice(options);
            args.push("--emit=llvm");
            let output = bcc(&args, &program);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{attribute}: {}",
                stderr(&output)
            );
            (stdout(&output), stderr(&output))
        };
        let (plain, quiet) = ir("", &[]);
        assert!(quiet.is_empty(), "{quiet}");
        for attribute in [
            "__attribute__((optimize(\"Ofast\")))",
            "__attribute__((optimize(\"fast-math\", \"O3\")))",
            "__attribute__((optimize(\"-funsafe-math-optimizations\")))",
            "__attribute__((optimize(\"wrapv\"), optimize(\"no-wrapv\"), optimize(\"fast-math\")))",
        ] {
            let (code, warnings) = ir(attribute, &[]);
            assert_eq!(code, plain, "{attribute}");
            assert_eq!(warnings.matches("warning:").count(), 1, "{warnings}");
            assert!(
                warnings.contains("in attribute 'optimize'") && warnings.contains("[-Wattributes]"),
                "{warnings}"
            );
        }
        let (_, warnings) = ir("__attribute__((optimize(\"Ofast\")))", &["-Wno-attributes"]);
        assert!(warnings.is_empty(), "{warnings}");
        // Once per unit and severity: a warning a pragma silenced or left a
        // warning does not keep a later one an error makes from failing.
        let mut args = gcc.to_vec();
        args.push("-fsyntax-only");
        let output = bcc(
            &args,
            "__attribute__((optimize(\"Ofast\"))) double f(double x) { return x; \
             }\n__attribute__((optimize(\"no-math-errno\"))) double g(double x) { return x; }\n",
        );
        assert_eq!(
            stderr(&output).matches("warning:").count(),
            1,
            "{}",
            stderr(&output)
        );
        for program in [
            "#pragma GCC diagnostic push\n#pragma GCC diagnostic ignored \
             \"-Wattributes\"\n__attribute__((optimize(\"no-math-errno\"))) int one(void) { \
             return 1; }\n#pragma GCC diagnostic pop\n#pragma GCC diagnostic error \
             \"-Wattributes\"\n__attribute__((optimize(\"fast-math\"))) int two(void) { return 2; \
             }\n",
            "#pragma GCC diagnostic push\n#pragma GCC diagnostic ignored \"-Wpragmas\"\n#pragma \
             GCC optimize(\"no-math-errno\")\n#pragma GCC diagnostic pop\n#pragma GCC \
             reset_options\n#pragma GCC diagnostic error \"-Wpragmas\"\n#pragma GCC \
             optimize(\"fast-math\")\n",
            "__attribute__((optimize(\"fast-math\"))) int one(void) { return 1; }\n#pragma GCC \
             diagnostic error \"-Wattributes\"\n__attribute__((optimize(\"fast-math\"))) int \
             two(void) { return 2; }\n",
        ] {
            let output = bcc(&args, program);
            assert_eq!(
                output.status.code(),
                Some(1),
                "{program}: {}",
                stderr(&output)
            );
            assert!(
                stderr(&output).contains("error: bcc ignores"),
                "{}",
                stderr(&output)
            );
        }
        // `-Werror` makes the warning an error, of the attribute and of the
        // pragma alike, which fails the unit and writes no object.
        for program in [
            "__attribute__((optimize(\"Ofast\"))) double f(double x) { return x * 2; }\n",
            "#pragma GCC optimize \"fast-math\"\ndouble f(double x) { return x * 2; }\n",
        ] {
            let object = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                "optimize-werror-{}-{}.o",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let object_text = object.to_str().unwrap();
            let mut args = gcc.to_vec();
            args.extend_from_slice(&["-Werror", "-c", "-o", object_text]);
            let output = bcc(&args, program);
            assert_eq!(
                output.status.code(),
                Some(1),
                "{program}: {}",
                stderr(&output)
            );
            assert!(
                stderr(&output).contains("error: bcc ignores"),
                "{}",
                stderr(&output)
            );
            assert!(!object.exists(), "{program}");
        }
        // Under -ffast-math the same options ask for nothing more, and
        // `math-errno` asks for more than the command line gives.
        let (_, warnings) = ir("__attribute__((optimize(\"Ofast\")))", &["-ffast-math"]);
        assert!(warnings.is_empty(), "{warnings}");
        for (attribute, options, option) in [
            (
                "__attribute__((optimize(\"math-errno\")))",
                &["-ffast-math"][..],
                "math-errno",
            ),
            ("__attribute__((optimize(\"wrapv\")))", &[][..], "wrapv"),
            (
                "__attribute__((optimize(\"rounding-math\")))",
                &[][..],
                "rounding-math",
            ),
        ] {
            let mut args = gcc.to_vec();
            args.extend_from_slice(options);
            args.push("-fsyntax-only");
            let output = bcc(
                &args,
                &format!("{attribute} double f(double x) {{ return x; }}\n"),
            );
            assert_eq!(output.status.code(), Some(1), "{attribute}");
            assert!(
                stderr(&output).contains(&format!(
                    "bcc does not implement attribute 'optimize' with '{option}'"
                )),
                "{attribute}: {}",
                stderr(&output)
            );
        }
    }

    /// GCC 14 redefines the floating-point macros after `#pragma GCC
    /// optimize`, which `push_options` saves and `pop_options` and
    /// `reset_options` restore, as bcc does while it compiles with strict
    /// semantics; the pragma's warning comes once, and replacing the
    /// program's own definition is a redefinition.
    #[test]
    fn gcc_optimize_pragmas_redefine_the_floating_point_macros() {
        let program = "#pragma GCC push_options\n#pragma GCC optimize \"fast-math\"\nint a = \
                       __FAST_MATH__ + __FINITE_MATH_ONLY__ + __NO_MATH_ERRNO__;\n#pragma GCC \
                       optimize \"no-math-errno\"\n#pragma GCC pop_options\n#ifdef \
                       __FAST_MATH__\nint b;\n#endif\nint c = __FINITE_MATH_ONLY__;\n#pragma GCC \
                       optimize \"associative-math\"\n#ifdef __ASSOCIATIVE_MATH__\nint \
                       d;\n#endif\n#pragma GCC reset_options\n#ifdef __ASSOCIATIVE_MATH__\nint \
                       e;\n#endif\n";
        let output = bcc(
            &[
                "--compiler-identity=gcc",
                "--target=x86_64-unknown-linux-gnu",
                "--emit=llvm",
            ],
            program,
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let text = stdout(&output);
        for (line, wanted) in [
            ("@a = global [4 x i8] c\"\\03\\00\\00\\00\"", true),
            ("@b =", false),
            ("@c = global [4 x i8] zeroinitializer", true),
            ("@d =", true),
            ("@e =", false),
        ] {
            assert_eq!(text.contains(line), wanted, "{line}\n{text}");
        }
        let warnings = stderr(&output);
        assert_eq!(warnings.matches("warning:").count(), 1, "{warnings}");
        assert!(
            warnings.contains("'fast-math' in '#pragma GCC optimize'")
                && warnings.contains("[-Wpragmas]"),
            "{warnings}"
        );
        let output = bcc(
            &[
                "--compiler-identity=gcc",
                "-Werror",
                "-Wno-pragmas",
                "--emit=llvm",
            ],
            "#define __FAST_MATH__ 7\n#pragma GCC optimize(\"fast-math\")\nint x = \
             __FAST_MATH__;\n",
        );
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("__FAST_MATH__"),
            "{}",
            stderr(&output)
        );
    }

    /// A pragma repeated after a function definition redefines nothing of
    /// the program's (GCC 14 is silent), a C23 enumeration with an
    /// underlying type is no function body, and an ignored option in a
    /// system header, which reports nothing, leaves the program's own
    /// occurrence its warning.
    #[test]
    fn gcc_optimize_pragmas_keep_their_own_state() {
        for (flags, program) in [
            (
                &["-O0"][..],
                "#pragma GCC optimize (\"O2\")\nint f(int x) { return x * 2; }\n#pragma GCC \
                 optimize (\"O2\")\nint g(int x) { return x * 3; }\n",
            ),
            (
                &["-O2"][..],
                "#pragma GCC optimize (\"Os\")\nint f(int x) { return x * 2; }\n#pragma GCC \
                 optimize (\"Os\")\nint g(int x) { return x * 3; }\n",
            ),
        ] {
            let mut args = vec!["--compiler-identity=gcc", "-Wall", "-Werror", "--emit=llvm"];
            args.extend_from_slice(flags);
            let output = bcc(&args, program);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{program}: {}",
                stderr(&output)
            );
        }
        let output = bcc(
            &[
                "--compiler-identity=gcc",
                "-std=gnu23",
                "-Wno-pragmas",
                "--emit=llvm",
            ],
            "#pragma GCC optimize (\"fast-math\")\nenum E : int { A1 };\n#pragma GCC \
             reset_options\n#ifdef __FAST_MATH__\nint mark_fast;\n#else\nint \
             mark_strict;\n#endif\n",
        );
        assert!(
            globals(&output).contains("mark_strict "),
            "{}",
            stdout(&output)
        );
        // A parenthesized name after a tag begins a declarator, so the
        // definition's end puts the command line's options back and the
        // macros stay, as GCC 14 compiles it.
        for tag in [
            "struct S { int a; }; struct S",
            "union U { int a; }; union U",
            "enum E { A }; enum E",
        ] {
            let output = bcc(
                &["--compiler-identity=gcc", "-Wno-pragmas", "--emit=llvm"],
                &format!(
                    "#pragma GCC optimize (\"fast-math\")\n{tag} (f)(void) {{ return f(); \
                     }}\n#pragma GCC reset_options\n#ifdef __FAST_MATH__\nint \
                     mark_fast;\n#else\nint mark_strict;\n#endif\n"
                ),
            );
            assert!(
                globals(&output).contains("mark_fast "),
                "{tag}: {}",
                stderr(&output)
            );
        }
        let directory = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("optimize-system-header-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("sys.h"),
            "#pragma GCC system_header\n#pragma GCC optimize \
             (\"fast-math\")\n__attribute__((optimize(\"fast-math\"))) static inline double \
             sys_f(double x) { return x * 2; }\n#pragma GCC reset_options\n",
        )
        .unwrap();
        let include = format!("-I{}", directory.display());
        for (flag, program) in [
            (
                "-Werror=attributes",
                "#include \"sys.h\"\n__attribute__((optimize(\"fast-math\"))) double g(double x) \
                 { return x * 3; }\n",
            ),
            (
                "-Werror=pragmas",
                "#include \"sys.h\"\n#pragma GCC optimize (\"fast-math\")\ndouble g(double x) { \
                 return x * 3; }\n",
            ),
        ] {
            let output = bcc(
                &["--compiler-identity=gcc", flag, &include, "-fsyntax-only"],
                program,
            );
            assert_eq!(
                output.status.code(),
                Some(1),
                "{program}: {}",
                stderr(&output)
            );
            assert!(
                stderr(&output).contains("error: bcc ignores"),
                "{}",
                stderr(&output)
            );
        }
    }

    /// The macros GCC 14.2 defines after each step of every one- and
    /// two-step sequence of `#pragma GCC optimize`, `push_options`,
    /// `pop_options`, `reset_options` and function definitions, and of
    /// chosen longer ones (a pragma repeated after a function, the
    /// program's own definitions), under six command lines, with GCC's
    /// count of "redefined" warnings, as
    /// `scripts/optimize_pragma_macros.py` recorded them: bcc defines the
    /// same, but refuses `no-fast-math` where the command line gives fast
    /// math up, since the functions after it may rely on it.
    #[test]
    fn gcc_optimize_pragma_macros_match_gcc() {
        let fixture = include_str!("../fixtures/semantic/optimize-pragma-macros.list");
        let cases: Vec<(&str, &str, &str, usize)> = fixture
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let mut fields = line.split('|');
                (
                    fields.next().unwrap(),
                    fields.next().unwrap(),
                    fields.next().unwrap(),
                    fields.next().unwrap().parse().unwrap(),
                )
            })
            .collect();
        assert!(cases.len() > 900, "{}", cases.len());
        let failures: Vec<String> = std::thread::scope(|scope| {
            let workers: Vec<_> = cases
                .chunks(cases.len().div_ceil(4))
                .map(|chunk| {
                    scope.spawn(move || {
                        let mut failures = Vec::new();
                        for &(flags, steps, defined, redefined) in chunk {
                            if let Some(failure) =
                                optimize_pragma_case(flags, steps, defined, redefined)
                            {
                                failures.push(failure);
                            }
                        }
                        failures
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|worker| worker.join().unwrap())
                .collect()
        });
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The unit `scripts/optimize_pragma_macros.py` writes for `steps`: an
    /// object for each macro defined before the first step and after each.
    fn optimize_pragma_unit(steps: &str) -> String {
        const MACROS: [(&str, &str); 10] = [
            ("__OPTIMIZE__", "optimize"),
            ("__OPTIMIZE_SIZE__", "size"),
            ("__FAST_MATH__", "fast"),
            ("__FINITE_MATH_ONLY__", "finite"),
            ("__NO_MATH_ERRNO__", "errno"),
            ("__NO_SIGNED_ZEROS__", "zeros"),
            ("__NO_TRAPPING_MATH__", "trapping"),
            ("__RECIPROCAL_MATH__", "reciprocal"),
            ("__ASSOCIATIVE_MATH__", "associative"),
            ("__SUPPORT_SNAN__", "snan"),
        ];
        let mut text = String::new();
        let probe = |text: &mut String, index: usize| {
            for (name, short) in MACROS {
                let directive = if name == "__FINITE_MATH_ONLY__" {
                    "#if"
                } else {
                    "#ifdef"
                };
                writeln!(
                    text,
                    "{directive} {name}\nint s{index}_{short} = 1;\n#endif"
                )
                .unwrap();
            }
        };
        probe(&mut text, 0);
        for (index, step) in steps.split(' ').enumerate() {
            let index = index + 1;
            match step {
                | "push" | "pop" | "reset" => writeln!(text, "#pragma GCC {step}_options").unwrap(),
                | "function" => writeln!(text, "void f{index}(void) {{}}").unwrap(),
                | "define-fast" => writeln!(text, "#define __FAST_MATH__ 7").unwrap(),
                | "define-fast-1" => writeln!(text, "#define __FAST_MATH__ 1").unwrap(),
                | "define-optimize" => writeln!(text, "#define __OPTIMIZE__ 2").unwrap(),
                | option => writeln!(text, "#pragma GCC optimize(\"{option}\")").unwrap(),
            }
            probe(&mut text, index);
        }
        text
    }

    /// Compares one case of the recorded macros and GCC's count of
    /// redefinition warnings, or returns how it differs.
    fn optimize_pragma_case(
        flags: &str,
        steps: &str,
        defined: &str,
        redefined: usize,
    ) -> Option<String> {
        let mut args = vec!["--compiler-identity=gcc", "-Wno-pragmas", "--emit=llvm"];
        args.extend(flags.split(' ').filter(|flag| !flag.is_empty()));
        let output = bcc(&args, &optimize_pragma_unit(steps));
        let text = stderr(&output);
        if output.status.code() == Some(1)
            && text.contains("bcc does not implement '#pragma GCC optimize' with 'no-fast-math'")
            && flags.contains("-f")
        {
            return None;
        }
        let mut got: Vec<&str> = Vec::new();
        let ir = stdout(&output);
        for line in ir.lines() {
            if let Some(name) = line
                .strip_prefix('@')
                .and_then(|line| line.split(' ').next())
                && name.starts_with('s')
            {
                got.push(name);
            }
        }
        got.sort_unstable();
        let got = got.join(" ");
        let warned = text
            .lines()
            .filter(|line| line.contains("redefined"))
            .count();
        (got != defined || warned != redefined || !output.status.success()).then(|| {
            format!(
                "[{flags}] {steps}: GCC {defined:?} with {redefined} redefinitions, bcc {got:?} \
                 with {warned} {text}"
            )
        })
    }

    /// Clang takes 16 bytes as always lock free where `cmpxchg16b` is
    /// there; GCC leaves them to libatomic whatever the processor.
    #[test]
    fn cx16_decides_sixteen_byte_lock_freedom_under_clang() {
        let program = "_Static_assert(__atomic_always_lock_free(16, 0) == WANT, \"16\");\n";
        for (args, want) in [
            (&["--compiler-identity=clang", "-mcx16"][..], "1"),
            (&["--compiler-identity=clang", "-march=x86-64-v2"][..], "1"),
            (
                &["--compiler-identity=clang", "-march=x86-64-v2", "-mno-cx16"][..],
                "0",
            ),
            (&["--compiler-identity=clang"][..], "0"),
            (&["--compiler-identity=gcc", "-mcx16"][..], "0"),
        ] {
            let define = format!("-DWANT={want}");
            let mut all = args.to_vec();
            all.extend_from_slice(&[define.as_str(), "-fsyntax-only"]);
            let output = bcc(&all, program);
            assert!(output.status.success(), "{args:?}: {}", stderr(&output));
        }
    }

    /// The functions of a region: one declared in it and defined after it,
    /// a static one defined in it and called after it, and an
    /// `always_inline` one defined in it, which `call_inline` calls after it.
    const REGION_BODY: &str = "\
unsigned declared(unsigned a, unsigned b);
static unsigned defined(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); }
static inline __attribute__((always_inline)) unsigned forced(unsigned a, unsigned b) {
  return __builtin_ia32_rdrand32_step(&a);
}
unsigned inside(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); }
";

    const AFTER_REGION: &str = "\
unsigned declared(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); }
unsigned call_defined(unsigned a, unsigned b) { return defined(a, b); }
";

    fn gcc_program(extra: &str) -> String {
        format!(
            "unsigned before(unsigned a, unsigned b);\n#ifdef __RDRND__\nint \
             rdrnd_before;\n#endif\n#pragma GCC push_options\n#pragma GCC \
             target(\"rdrnd\")\n#ifdef __RDRND__\nint rdrnd_inside;\n#endif\n{REGION_BODY}#pragma \
             GCC pop_options\n#ifdef __RDRND__\nint rdrnd_after;\n#endif\n{AFTER_REGION}{extra}"
        )
    }

    fn clang_program(extra: &str) -> String {
        format!(
            "#ifdef __RDRND__\nint rdrnd_before;\n#endif\n#pragma clang attribute \
             push(__attribute__((target(\"rdrnd\"))), apply_to = function)\n#ifdef __RDRND__\nint \
             rdrnd_inside;\n#endif\n{REGION_BODY}#pragma clang attribute \
             pop\n{AFTER_REGION}{extra}"
        )
    }

    /// GCC 14: the functions declared in the region have RDRAND, the one
    /// defined after it as well, having been declared in it; the feature
    /// macros say so within the region alone, `-E` included.
    #[test]
    fn gcc_regions_give_their_functions_and_macros_the_features() {
        let program = gcc_program("");
        let output = bcc(&["--compiler-identity=gcc", "--emit=llvm", "-O0"], &program);
        assert!(output.status.success(), "{}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("@rdrnd_inside"), "{text}");
        assert!(!text.contains("@rdrnd_before") && !text.contains("@rdrnd_after"));
        assert!(text.contains("+rdrnd"), "{text}");
        let preprocessed = bcc(&["--compiler-identity=gcc", "-E"], &program);
        let text = stdout(&preprocessed);
        assert!(text.contains("int rdrnd_inside;"), "{text}");
        assert!(!text.contains("rdrnd_before") && !text.contains("rdrnd_after"));
        assert!(text.contains("#pragma GCC target(\"rdrnd\")"), "{text}");
    }

    /// At the region's edges: a function defined after `pop_options` that
    /// uses the builtin itself, and one that calls the region's
    /// `always_inline` function, are refused in GCC's words.
    #[test]
    fn gcc_refuses_features_past_the_region() {
        let program = gcc_program(
            "unsigned after(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); \
             }\nunsigned call_forced(unsigned a, unsigned b) { return forced(a, b); }\n",
        );
        let output = bcc(
            &["--compiler-identity=gcc", "-O0", "-c", "-o", "-"],
            &program,
        );
        assert!(!output.status.success());
        let text = stderr(&output);
        assert!(
            text.contains("error: '__builtin_ia32_rdrand32_step' needs isa option -mrdrnd"),
            "{text}"
        );
        assert!(
            text.contains(
                "error: inlining failed in call to 'always_inline' 'forced': target specific \
                 option mismatch"
            ),
            "{text}"
        );
        assert_eq!(text.matches("error:").count(), 2, "{text}");
    }

    /// Clang 23: the same functions get the feature, and the macros stay
    /// the command line's.
    #[test]
    fn clang_regions_give_their_functions_the_features_and_no_macros() {
        let program = clang_program("");
        let output = bcc(
            &["--compiler-identity=clang", "--emit=llvm", "-O0"],
            &program,
        );
        assert!(output.status.success(), "{}", stderr(&output));
        let text = stdout(&output);
        assert!(!text.contains("@rdrnd_inside") && !text.contains("@rdrnd_before"));
        assert!(text.contains("+rdrnd"), "{text}");
        let refused = clang_program(
            "unsigned after(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); \
             }\nunsigned call_forced(unsigned a, unsigned b) { return forced(a, b); }\n",
        );
        let output = bcc(
            &["--compiler-identity=clang", "-O0", "-c", "-o", "-"],
            &refused,
        );
        let text = stderr(&output);
        assert!(
            text.contains("error: '__builtin_ia32_rdrand32_step' needs target feature rdrnd"),
            "{text}"
        );
        assert!(
            text.contains(
                "error: always_inline function 'forced' requires target feature 'rdrnd', but \
                 would be inlined into function 'call_forced' that is compiled without support \
                 for 'rdrnd'"
            ),
            "{text}"
        );
        assert_eq!(text.matches("error:").count(), 2, "{text}");
    }

    /// Clang ignores GCC's pragma, and GCC Clang's: a function in either
    /// region of the other compiler lacks the feature. GCC 14 has not
    /// declared the builtin then, so its call is an implicit declaration.
    #[test]
    fn each_compiler_ignores_the_others_pragma() {
        let body =
            "unsigned f(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); }\n";
        let gcc_region = format!("#pragma GCC target(\"rdrnd\")\n{body}");
        let output = bcc(
            &["--compiler-identity=clang", "-O0", "-c", "-o", "-"],
            &gcc_region,
        );
        assert!(
            stderr(&output).contains("needs target feature rdrnd"),
            "{}",
            stderr(&output)
        );
        let clang_region = format!(
            "#pragma clang attribute push(__attribute__((target(\"rdrnd\"))), apply_to = \
             function)\n{body}#pragma clang attribute pop\n"
        );
        let output = bcc(
            &["--compiler-identity=gcc", "-O0", "-c", "-o", "-"],
            &clang_region,
        );
        assert!(
            stderr(&output)
                .contains("implicit declaration of function: `__builtin_ia32_rdrand32_step`"),
            "{}",
            stderr(&output)
        );
    }

    /// GCC appends each pragma's strings to the list in force,
    /// `reset_options` returns to the command line's, and `arch=` names a
    /// processor's features, macros included.
    #[test]
    fn gcc_lists_accumulate_and_reset() {
        let program = "#pragma GCC target(\"avx\")\n#pragma GCC target(\"rdseed\")\n#if \
                       defined(__AVX__) && defined(__RDSEED__)\nint both;\n#endif\n#pragma GCC \
                       reset_options\n#ifndef __AVX__\nint reset;\n#endif\n#pragma GCC \
                       target(\"arch=haswell\")\n#if defined(__AVX2__) && defined(__FMA__)\nint \
                       haswell;\n#endif\n#pragma GCC target(\"no-avx\")\n#if !defined(__AVX2__) \
                       && defined(__SSE4_2__)\nint narrowed;\n#endif\n";
        let output = bcc(&["--compiler-identity=gcc", "-E"], program);
        let text = stdout(&output);
        for name in ["both", "reset", "haswell", "narrowed"] {
            assert!(text.contains(&format!("int {name};")), "{name}: {text}");
        }
    }

    /// What GCC ignores with a warning or refuses, in its words.
    #[test]
    fn gcc_pragma_faults_are_reported_in_gccs_words() {
        let program = "#pragma GCC pop_options\n#pragma GCC target(bmi2)\n#pragma GCC \
                       target(\"rdrnd\") junk\n#pragma GCC target(\"nosuch\")\n#pragma GCC \
                       target(\"rdrnd\"\n#pragma GCC push_options extra\nint f(void) {\n#pragma \
                       GCC target(\"rdrnd\")\n  return 0;\n}\n#ifdef __RDRND__\n#error the \
                       pragmas set nothing\n#endif\n";
        let output = bcc(&["--compiler-identity=gcc", "-fsyntax-only"], program);
        let text = stderr(&output);
        for expected in [
            "warning: '#pragma GCC pop_options' without a corresponding '#pragma GCC \
             push_options' [-Wpragmas]",
            "warning: '#pragma GCC option' is not a string [-Wpragmas]",
            "error: '#pragma GCC target' string is badly formed",
            "error: attribute 'target' argument 'nosuch' is unknown",
            "warning: '#pragma GCC target (string [,string]...)' does not have a final ')' \
             [-Wpragmas]",
            "warning: junk at end of '#pragma GCC push_options' [-Wpragmas]",
            "error: '#pragma GCC option' is not allowed inside functions",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
    }

    /// Clang's refusals of an unbalanced pragma.
    #[test]
    fn clang_refuses_unbalanced_attribute_pragmas() {
        let output = bcc(
            &["--compiler-identity=clang", "-fsyntax-only"],
            "#pragma clang attribute pop\nint x;\n#pragma clang attribute \
             push(__attribute__((target(\"rdrnd\"))), apply_to = function)\nint f(void);\n",
        );
        let text = stderr(&output);
        assert!(
            text.contains(
                "error: '#pragma clang attribute pop' with no matching '#pragma clang attribute \
                 push'"
            ),
            "{text}"
        );
        assert!(
            text.contains("error: unterminated '#pragma clang attribute push' at end of file"),
            "{text}"
        );
    }

    /// Clang's forms: the outermost region's `target` wins, a group opened
    /// by a bare `push` takes its attribute from a later pragma, namespaces
    /// pop their own groups, and the operands are macro-replaced.
    #[test]
    fn clang_attribute_forms_apply_as_in_clang() {
        let program = "#define TARGET __attribute__((target(\"rd\" \"rnd\")))\n#pragma clang \
                       attribute push(TARGET, apply_to = any(function))\n#pragma clang attribute \
                       push(__attribute__((target(\"rdseed\"))), apply_to = function)\nunsigned \
                       nested(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); \
                       }\n#pragma clang attribute pop\n#pragma clang attribute pop\n#pragma clang \
                       attribute push\n#pragma clang attribute \
                       (__attribute__((target(\"rdrnd\"))), apply_to = function)\nunsigned \
                       grouped(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); \
                       }\n#pragma clang attribute pop\n#pragma clang attribute \
                       ns.push(__attribute__((target(\"rdrnd\"))), apply_to = function)\nunsigned \
                       named(unsigned a, unsigned b) { return __builtin_ia32_rdrand32_step(&a); \
                       }\n#pragma clang attribute ns.pop\n";
        let output = bcc(
            &["--compiler-identity=clang", "-O0", "-c", "-o", "-"],
            program,
        );
        assert!(output.status.success(), "{}", stderr(&output));
    }

    /// The feature macros GCC 14 defines after each feature bcc's command
    /// line implements turned on (or none) and then each such or baseline
    /// feature turned off (or none), each in a pragma of its own, as
    /// `scripts/generate_x86_gcc_pragma_matrix.py` measured them: GCC turns
    /// on what a feature needs, off what needs it, and keeps on what one
    /// pragma brought by default after a later pragma turns its source off.
    /// The same options give the code its features.
    #[test]
    fn gcc_pragma_macros_follow_gccs_matrix() {
        const MACROS: [&str; 35] = [
            "__SSE3__",
            "__SSSE3__",
            "__SSE4_1__",
            "__SSE4_2__",
            "__POPCNT__",
            "__CRC32__",
            "__AVX__",
            "__AVX2__",
            "__FMA__",
            "__F16C__",
            "__BMI__",
            "__BMI2__",
            "__LZCNT__",
            "__MOVBE__",
            "__AES__",
            "__PCLMUL__",
            "__XSAVE__",
            "__LAHF_SAHF__",
            "__RDRND__",
            "__RDSEED__",
            "__SHA__",
            "__ADX__",
            "__FSGSBASE__",
            "__XSAVEOPT__",
            "__XSAVEC__",
            "__XSAVES__",
            "__CLFLUSHOPT__",
            "__CLWB__",
            "__RDPID__",
            "__MMX__",
            "__FXSR__",
            "__SSE__",
            "__SSE_MATH__",
            "__SSE2__",
            "__SSE2_MATH__",
        ];
        let expected = fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/preprocessing/gcc-target-pragma.matrix"),
        )
        .unwrap();
        let mut source = String::new();
        for line in expected.lines() {
            let label = line.split(": ").next().unwrap();
            let (enable, disable) = label.split_once(",no-").unwrap();
            source.push_str("#pragma GCC push_options\n");
            if !enable.is_empty() {
                writeln!(source, "#pragma GCC target(\"{enable}\")").unwrap();
            }
            if !disable.is_empty() {
                writeln!(source, "#pragma GCC target(\"no-{disable}\")").unwrap();
            }
            writeln!(source, "REGION \"{label}\"").unwrap();
            for name in MACROS {
                writeln!(source, "#ifdef {name}\n\"{name}\"\n#endif").unwrap();
            }
            source.push_str("#pragma GCC pop_options\n");
        }
        let output = bcc(&["--compiler-identity=gcc", "-E"], &source);
        assert!(output.status.success(), "{}", stderr(&output));
        let mut rows: Vec<Vec<String>> = Vec::new();
        for line in stdout(&output).lines() {
            let line = line.trim();
            if let Some(label) = line.strip_prefix("REGION ") {
                rows.push(vec![label.trim_matches('"').to_owned()]);
            } else if line.starts_with('"')
                && let Some(row) = rows.last_mut()
            {
                row.push(line.trim_matches('"').to_owned());
            }
        }
        let mut actual = String::new();
        for mut row in rows {
            let label = row.remove(0);
            row.sort();
            writeln!(actual, "{label}: {}", row.join(" ")).unwrap();
        }
        let differences: Vec<_> = expected
            .lines()
            .zip(actual.lines())
            .filter(|(want, got)| want != got)
            .collect();
        assert!(
            differences.is_empty() && expected.lines().count() == actual.lines().count(),
            "{} of {} cases differ, first: {:#?}",
            differences.len(),
            expected.lines().count(),
            differences.iter().take(8).collect::<Vec<_>>()
        );
    }

    const RDRAND_BODY: &str = "{ unsigned x; return __builtin_ia32_rdrand32_step(&x); }";

    /// A body keeps the features its definition had. Clang ignores, with its
    /// warning, a `target` a later declaration adds, from a pragma region
    /// or written: the earlier body is neither given AVX2 nor allowed
    /// RDRAND.
    #[test]
    fn clang_regions_never_change_an_earlier_definition() {
        let vector = "typedef int V __attribute__((vector_size(32))); void add(V *p, V *a, V *b) \
                      { *p = *a + *b; }\n#pragma clang attribute \
                      push(__attribute__((target(\"avx2\"))), apply_to = function)\nvoid add(V *, \
                      V *, V *);\n#pragma clang attribute pop\n";
        let output = bcc(
            &["--compiler-identity=clang", "-O2", "-S", "-o", "-"],
            vector,
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("warning: attribute declaration must precede definition"),
            "{}",
            stderr(&output)
        );
        assert!(!stdout(&output).contains("ymm"), "{}", stdout(&output));
        for later in [
            "#pragma clang attribute push(__attribute__((target(\"rdrnd\"))), apply_to = \
             function)\nint f(void);\n#pragma clang attribute pop\n",
            "__attribute__((target(\"rdrnd\"))) int f(void);\n",
        ] {
            let program = format!("int f(void) {RDRAND_BODY}\n{later}");
            let output = bcc(
                &["--compiler-identity=clang", "-O0", "-S", "-o", "-"],
                &program,
            );
            assert!(
                stderr(&output).contains("needs target feature rdrnd"),
                "{later}: {}",
                stderr(&output)
            );
        }
    }

    /// GCC keeps an earlier declaration's options where a later one's
    /// `target` leaves every option as the command line has it (a
    /// `no-rdrnd` region), before or after the definition, and replaces them
    /// with any other.
    #[test]
    fn gcc_redeclarations_keep_or_replace_options_as_gcc_does() {
        for program in [
            format!(
                "#pragma GCC target(\"rdrnd\")\nint f(void);\n#pragma GCC reset_options\n#pragma \
                 GCC target(\"no-rdrnd\")\nint f(void) {RDRAND_BODY}\n"
            ),
            format!(
                "#pragma GCC target(\"rdrnd\")\nint f(void) {RDRAND_BODY}\n#pragma GCC \
                 reset_options\n#pragma GCC target(\"no-rdrnd\")\nint f(void);\n"
            ),
        ] {
            let output = bcc(
                &["--compiler-identity=gcc", "-O0", "-S", "-o", "-"],
                &program,
            );
            assert!(output.status.success(), "{program}: {}", stderr(&output));
            assert!(stdout(&output).contains("rdrand"), "{program}");
        }
        let replaced = format!(
            "__attribute__((target(\"rdrnd\"))) int f(void) \
             {RDRAND_BODY}\n__attribute__((target(\"rdseed\"))) int f(void);\n"
        );
        let output = bcc(
            &["--compiler-identity=gcc", "-O0", "-S", "-o", "-"],
            &replaced,
        );
        assert!(
            stderr(&output).contains("needs isa option -mrdrnd"),
            "{}",
            stderr(&output)
        );
    }

    /// Popping one namespace's group leaves a later group of another.
    #[test]
    fn clang_pops_only_their_namespace() {
        let program = format!(
            "#pragma clang attribute first.push(__attribute__((target(\"avx2\"))), apply_to = \
             function)\n#pragma clang attribute second.push(__attribute__((target(\"rdrnd\"))), \
             apply_to = function)\n#pragma clang attribute first.pop\nint f(void) \
             {RDRAND_BODY}\n#pragma clang attribute second.pop\n"
        );
        let output = bcc(
            &["--compiler-identity=clang", "-O0", "-S", "-o", "-"],
            &program,
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stdout(&output).contains("rdrand"), "{}", stdout(&output));
    }

    /// What bcc does not carry out of `#pragma clang attribute` it refuses
    /// by name: another attribute than `target`, and a region inside a
    /// function; what Clang refuses of the subjects, in Clang's words.
    #[test]
    fn clang_attribute_pragmas_refuse_what_bcc_does_not_apply() {
        let cases = [
            (
                "section(\"review\")",
                "function",
                "error: bcc does not implement attribute 'section' in '#pragma clang attribute'",
            ),
            (
                "target(\"rdrnd\")",
                "variable",
                "error: attribute 'target' cannot be applied to 'variable'",
            ),
            (
                "target(\"rdrnd\")",
                "any(function, variable)",
                "error: attribute 'target' cannot be applied to 'variable'",
            ),
            (
                "target(\"rdrnd\")",
                "bogus",
                "error: unknown attribute subject rule 'bogus'",
            ),
            (
                "target(\"rdrnd\")",
                "function bogus",
                "error: extra tokens after attribute in a '#pragma clang attribute push'",
            ),
        ];
        for (attribute, subjects, expected) in cases {
            let program = format!(
                "#pragma clang attribute push(__attribute__(({attribute})), apply_to = \
                 {subjects})\nint f(void) {{ return 0; }}\n#pragma clang attribute pop\n"
            );
            let output = bcc(&["--compiler-identity=clang", "-fsyntax-only"], &program);
            assert!(
                stderr(&output).contains(expected),
                "{subjects}: {}",
                stderr(&output)
            );
        }
        let inside = "int g(void) {\n#pragma clang attribute \
                      push(__attribute__((target(\"rdrnd\"))), apply_to = function)\n  extern int \
                      h(void);\n#pragma clang attribute pop\n  return 0;\n}\n";
        let output = bcc(&["--compiler-identity=clang", "-fsyntax-only"], inside);
        assert!(
            stderr(&output).contains(
                "error: bcc does not implement '#pragma clang attribute' inside a function"
            ),
            "{}",
            stderr(&output)
        );
        let member = "#pragma clang attribute push(__attribute__((target(\"rdrnd\"))), apply_to = \
                      function(is_member))\nint f(void) { unsigned x; return \
                      __builtin_ia32_rdrand32_step(&x); }\n#pragma clang attribute pop\n";
        let output = bcc(
            &["--compiler-identity=clang", "-O0", "-S", "-o", "-"],
            member,
        );
        assert!(
            stderr(&output).contains("needs target feature rdrnd"),
            "{}",
            stderr(&output)
        );
    }

    /// GCC reads a pragma's string as its value, escapes decoded.
    #[test]
    fn gcc_pragma_strings_are_decoded() {
        let program = format!("#pragma GCC target(\"rd\\162nd\")\nint f(void) {RDRAND_BODY}\n");
        let output = bcc(
            &["--compiler-identity=gcc", "-O0", "-S", "-o", "-"],
            &program,
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stdout(&output).contains("rdrand"));
    }

    /// GCC 14's x86 builtin declarations, measured by
    /// `scripts/generate_x86_gcc_builtin_isa.py`: `__has_builtin` for every
    /// x86 builtin of bcc's registry in each state of a translation unit
    /// (options, target pragmas, `target` attributes of each spelling and
    /// place, an ordinary call of a function named `target`, each intrinsic
    /// header), compiled and under `-E`, and how a direct call of one
    /// builtin of each extension fares in each context: as GCC answers,
    /// with no disagreement. Under `-E` GCC reads no attribute.
    #[test]
    fn gcc_builtin_declarations_match_gcc_14() {
        let matrix = include_str!("../fixtures/preprocessing/gcc-builtin-declarations.matrix");
        let unescape = |field: &str| -> String {
            if field == "-" {
                return String::new();
            }
            let mut text = String::new();
            let mut characters = field.chars();
            while let Some(character) = characters.next() {
                if character != '\\' {
                    text.push(character);
                    continue;
                }
                match characters.next() {
                    | Some('n') => text.push('\n'),
                    | Some('s') => text.push(' '),
                    | Some(other) => text.push(other),
                    | None => {},
                }
            }
            text
        };
        let options = |field: &str| -> Vec<String> {
            if field == "-" {
                Vec::new()
            } else {
                field.split(',').map(str::to_owned).collect()
            }
        };
        let mut names: Vec<&str> = Vec::new();
        let mut states = Vec::new();
        let mut calls = Vec::new();
        for line in matrix.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split(' ').collect();
            match fields[0] {
                | "names" => names = fields[1..].to_vec(),
                | "state" => states.push(fields),
                | _ => calls.push(fields),
            }
        }
        let mut failures = Vec::new();
        for state in &states {
            let (label, mode, body) = (state[1], state[2], state[4] == "1");
            let mut source = unescape(state[5]);
            for (index, name) in names.iter().enumerate() {
                let probe = if body {
                    format!("__attribute__((used)) static int probe_{index};")
                } else {
                    format!("int probe_{index};")
                };
                _ = write!(source, "#if __has_builtin({name})\n{probe}\n#endif\n");
            }
            source.push_str(&unescape(state[6]));
            let mut args = vec![
                "--compiler-identity=gcc".to_owned(),
                "-ffreestanding".to_owned(),
            ];
            args.extend(options(state[3]));
            if mode == "preprocess" {
                args.push("-E".to_owned());
            } else {
                args.extend(["-S".to_owned(), "-o".to_owned(), "-".to_owned()]);
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let output = bcc(&args, &source);
            assert!(
                output.status.success(),
                "{label} {mode}:\n{}",
                stderr(&output)
            );
            let text = stdout(&output);
            let mut present = vec![false; names.len()];
            for (at, _) in text.match_indices("probe_") {
                let digits: String = text[at + 6..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                if let Ok(index) = digits.parse::<usize>() {
                    present[index] = true;
                }
            }
            for (index, expected) in state[7].chars().enumerate() {
                if present[index] != (expected == '1') {
                    failures.push(format!("{label} {mode}: {} {expected}", names[index]));
                }
            }
        }
        for call in &calls {
            let (label, expected, source) = (call[1], call[2], unescape(call[4]));
            let mut args = vec![
                "--compiler-identity=gcc".to_owned(),
                "-ffreestanding".to_owned(),
            ];
            args.extend(options(call[3]));
            args.extend(["-S".to_owned(), "-o".to_owned(), "-".to_owned()]);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let output = bcc(&args, &source);
            let messages = stderr(&output);
            // bcc's lowering refuses some of these builtins by name in a
            // direct call (`__builtin_ia32_addsubpd`, `phaddd128`,
            // `crc32di`, `monitor`: their headers' intrinsics are C), which
            // it reaches only once semantic analysis took the call.
            let outcome = if output.status.success()
                || messages.contains("not yet supported by lowering: this builtin")
            {
                "ok"
            } else if messages.contains("implicit declaration of function") {
                "implicit"
            } else if messages.contains("needs isa option") {
                "isa"
            } else {
                "error"
            };
            if outcome != expected {
                failures.push(format!(
                    "call {label}: {outcome}, GCC {expected}:\n{source}{messages}"
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "{} disagreements:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
