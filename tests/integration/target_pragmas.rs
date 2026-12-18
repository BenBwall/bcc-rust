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
    /// region of the other compiler lacks the feature.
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
            stderr(&output).contains("needs isa option -mrdrnd"),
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
}
