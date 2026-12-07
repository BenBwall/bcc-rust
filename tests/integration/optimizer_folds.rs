//! The folds an optimizing compilation performs where GCC's tests expect
//! them (`gcc.c-torture/execute`: `20020720-1.c`, `20041114-1.c`,
//! `compare-3.c`, `shiftopt-1.c`, `ieee/compare-fp-3.c`, `ieee/fp-cmp-6.c`,
//! `ieee/fp-cmp-9.c`, `bcp-1.c`, `builtin-constant.c`), on C programs: the
//! code the folds remove is gone, and no fold changes a value.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "CLI tests own process arguments and output."
)]
mod tests {
    use std::process::{
        Command,
        Output,
    };

    fn bcc(flags: &[&str], source: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["--target=x86_64-unknown-linux-gnu", "-w"])
            .args(flags)
            .args(["--input", source])
            .output()
            .unwrap()
    }

    /// Builds `source` with each back end under `flags` and returns what
    /// the programs print, on the host that runs them.
    fn compiled(name: &str, flags: &[&str], source: &str) -> Vec<(String, String)> {
        let mut printed = Vec::new();
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return printed;
        }
        for backend in ["llvm", "native"] {
            let path =
                std::env::temp_dir().join(format!("folds-{}-{name}-{backend}", std::process::id()));
            let mut arguments = flags.to_vec();
            arguments.extend(["--backend", backend, "-o", path.to_str().unwrap()]);
            let output = bcc(&arguments, source);
            assert!(
                output.status.success(),
                "{name} {flags:?} {backend}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let run = Command::new(&path).output().unwrap();
            std::fs::remove_file(&path).unwrap();
            assert_eq!(run.status.code(), Some(0), "{name} {flags:?} {backend}");
            printed.push((
                format!("{flags:?} {backend}"),
                String::from_utf8(run.stdout).unwrap(),
            ));
        }
        printed
    }

    /// Nothing defines `removed`: the optimized module has no call of it,
    /// so it runs in the interpreter and links with both back ends.
    #[test]
    fn optimizing_removes_the_calls_that_decided_conditions_guard() {
        const SOURCE: &str = FOLDS;
        let ir = bcc(&["--opt=bcc", "--emit=ir"], SOURCE);
        let text = String::from_utf8_lossy(&ir.stdout);
        assert!(ir.status.success(), "{ir:?}");
        assert!(text.contains("function @removed() external"), "{text}");
        assert!(!text.contains("call @removed"), "{text}");
        let interpreted = bcc(&["--opt=bcc", "--interpret"], SOURCE);
        assert_eq!(interpreted.status.code(), Some(0), "{interpreted:?}");
        drop(compiled("removed", &["--opt=bcc"], SOURCE));
        // Without the optimizer the calls stay: the folds are its work.
        let unoptimized = bcc(&["--opt=none", "--emit=ir"], SOURCE);
        assert!(String::from_utf8_lossy(&unoptimized.stdout).contains("call @removed"));
    }

    /// The module keeps the floating exceptions under `-fsignaling-nans`,
    /// where removing an ordered comparison of a NaN would drop one: the
    /// floating conditions stay, and the integer ones still fold.
    #[test]
    fn floating_folds_stop_where_the_exceptions_are_kept() {
        const SOURCE: &str = "double fabs(double);
void removed_floating(void);
void removed_integer(void);
void f(double x, double y, int a, int b) {
    if (fabs(x) < 0.0) removed_floating();
    if (x < y && x > y) removed_floating();
    if (a < b && a > b) removed_integer();
}
";
        let ir = bcc(&["--opt=bcc", "-fsignaling-nans", "--emit=ir"], SOURCE);
        let text = String::from_utf8_lossy(&ir.stdout);
        assert!(ir.status.success(), "{ir:?}");
        assert_eq!(text.matches("call @removed_floating").count(), 2, "{text}");
        assert!(!text.contains("call @removed_integer"), "{text}");
        // A program that supplies its own `fabs` keeps the comparison too.
        let ir = bcc(&["--opt=bcc", "-fno-builtin-fabs", "--emit=ir"], SOURCE);
        let text = String::from_utf8_lossy(&ir.stdout);
        assert_eq!(text.matches("call @removed_floating").count(), 1, "{text}");
    }

    /// The same expressions on operands read from volatile objects: NaNs,
    /// signed zeros, infinities and the ends of the integer ranges give
    /// the values GCC and Clang compute at every level.
    #[test]
    fn folded_comparisons_keep_their_values_for_every_operand() {
        const SOURCE: &str = VALUES;
        for flags in [&["--opt=none"][..], &["--opt=bcc"], &["-O2"]] {
            let mut arguments = flags.to_vec();
            arguments.push("--interpret");
            let interpreted = bcc(&arguments, SOURCE);
            assert_eq!(
                interpreted.status.code(),
                Some(0),
                "{flags:?} {interpreted:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&interpreted.stdout),
                VALUES_EXPECTED,
                "{flags:?}"
            );
            for (what, printed) in compiled("values", flags, SOURCE) {
                assert_eq!(printed, VALUES_EXPECTED, "{what}");
            }
        }
    }

    /// `__builtin_constant_p` is answered after inlining and constant
    /// propagation when the optimizer runs, and is zero without it, as in
    /// GCC and Clang: bit by bit, a propagated local, an argument of an
    /// inlined call and arithmetic on it are constants; an operand with
    /// side effects, a pointer, a global and an argument that is not
    /// inlined are not; `!`, `?:`, `&&`, `switch` and a loop condition see
    /// the late answer; an array bound keeps the front end's zero (bit 9),
    /// as in Clang (GCC makes the array variable length and answers one).
    #[test]
    fn constant_queries_are_answered_after_inlining_when_optimizing() {
        const SOURCE: &str = BCP;
        const UNOPTIMIZED: &str = "17024\n";
        const OPTIMIZED: &str = "15111\n";
        for identity in ["clang", "gcc"] {
            let identity = format!("--compiler-identity={identity}");
            for (opt, expected) in [("--opt=none", UNOPTIMIZED), ("--opt=bcc", OPTIMIZED)] {
                let flags = [identity.as_str(), opt];
                let interpreted = bcc(&[flags[0], flags[1], "--interpret"], SOURCE);
                assert_eq!(
                    interpreted.status.code(),
                    Some(0),
                    "{flags:?} {interpreted:?}"
                );
                assert_eq!(
                    String::from_utf8_lossy(&interpreted.stdout),
                    expected,
                    "{flags:?}"
                );
                for (what, printed) in compiled("constant-p", &flags, SOURCE) {
                    assert_eq!(printed, expected, "{what}");
                }
            }
        }
        // No query reaches a back end or the printed module.
        let ir = bcc(&["--opt=bcc", "--emit=ir"], SOURCE);
        assert!(!String::from_utf8_lossy(&ir.stdout).contains("is_constant"));
    }

    /// A late answer decides control flow like any other value: a loop
    /// whose only exit is the query leaves when the answer is one, and the
    /// code after it is there to run. The first line is for a constant
    /// argument, the second for an unknown one.
    #[test]
    fn a_late_answer_can_be_a_loops_only_exit() {
        const SOURCE: &str = LOOPS;
        const UNOPTIMIZED: &str = "101 101 101 -4 5 6 0\n101 101 101 -4 5 6 0\n";
        const OPTIMIZED: &str = "-1 -2 -3 101 -5 -6 3\n101 101 101 -4 5 6 0\n";
        for identity in ["clang", "gcc"] {
            let identity = format!("--compiler-identity={identity}");
            for (opt, expected) in [("--opt=none", UNOPTIMIZED), ("--opt=bcc", OPTIMIZED)] {
                let flags = [identity.as_str(), opt];
                let interpreted = bcc(&[flags[0], flags[1], "--interpret"], SOURCE);
                assert_eq!(
                    interpreted.status.code(),
                    Some(0),
                    "{flags:?} {interpreted:?}"
                );
                assert_eq!(
                    String::from_utf8_lossy(&interpreted.stdout),
                    expected,
                    "{flags:?}"
                );
                for (what, printed) in compiled("loops", &flags, SOURCE) {
                    assert_eq!(printed, expected, "{what}");
                }
            }
        }
    }

    /// A query's operand is computed only for the query: a read that would
    /// trap is gone once the query is answered, at every bisect limit.
    #[test]
    fn a_constant_query_does_not_keep_its_operand() {
        const SOURCE: &str = "int printf(const char *, ...);
int far(const char *p) { return __builtin_constant_p(p[123456]); }
int (*volatile indirect)(const char *) = far;
int main(void) { printf(\"%d\\n\", indirect(\"hi\")); return 0; }
";
        for flags in [
            &["--opt=bcc"][..],
            &["--opt=bcc", "--opt-bisect-limit=0"],
            &["--passes=fold"],
        ] {
            let mut arguments = flags.to_vec();
            arguments.push("--interpret");
            let interpreted = bcc(&arguments, SOURCE);
            assert_eq!(
                interpreted.status.code(),
                Some(0),
                "{flags:?} {interpreted:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&interpreted.stdout),
                "0\n",
                "{flags:?}"
            );
        }
    }

    /// Compiles the file `source` to the object `object` with `backend`
    /// under `flags`.
    fn object(flags: &[&str], backend: &str, source: &std::path::Path, object: &std::path::Path) {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-unknown-linux-gnu",
                "-w",
                "--backend",
                backend,
            ])
            .args(flags)
            .arg("-c")
            .arg(source)
            .arg("-o")
            .arg(object)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{flags:?} {backend}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Runs the host `gcc` with `arguments` in `directory`, which must
    /// succeed.
    fn host_gcc(directory: &std::path::Path, arguments: &[&str]) {
        let output = Command::new("gcc")
            .current_dir(directory)
            .args(arguments)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "gcc {arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// What the program `name` in `directory` prints.
    fn printed(directory: &std::path::Path, name: &str) -> String {
        let run = Command::new(directory.join(name))
            .env("LD_LIBRARY_PATH", directory)
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(0), "{name}");
        String::from_utf8(run.stdout).unwrap()
    }

    /// A load through a symbol that another module replaces reads that
    /// module's object, optimized or not: a weak alias of an internal
    /// constant that the program defines itself, and a constant array of a
    /// shared library (`-fPIC`) that the executable defines too, whose
    /// definition comes first in symbol lookup. Linked by the host `gcc`.
    #[test]
    fn a_replaced_definition_is_read_at_run_time() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64"))
            || Command::new("gcc").arg("--version").output().is_err()
        {
            return;
        }
        let directory = std::env::temp_dir().join(format!("folds-replaced-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let write = |name: &str, text: &str| {
            let path = directory.join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        let alias = write(
            "alias.c",
            "static const int backing = 7;
extern const int exposed __attribute__((weak, alias(\"backing\")));
int get(void) { return exposed; }
int own(void) { return backing; }
",
        );
        drop(write(
            "main.c",
            "#include <stdio.h>
const int exposed = 23;
int get(void);
int own(void);
int main(void) { printf(\"%d %d %d\\n\", exposed, get(), own()); }
",
        ));
        let library = write(
            "library.c",
            "const int data[] = {7, 8};
__attribute__((visibility(\"hidden\"))) const int kept[] = {5, 6};
int get(void) { return data[1]; }
int own(void) { return kept[1]; }
",
        );
        drop(write(
            "program.c",
            "#include <stdio.h>
const int data[] = {23, 24};
int get(void);
int own(void);
int main(void) { printf(\"%d %d %d\\n\", data[1], get(), own()); }
",
        ));
        for backend in ["llvm", "native"] {
            for flags in [&["--opt=none"][..], &["--passes=gvn"], &["--opt=bcc"]] {
                let what = format!("{flags:?} {backend}");
                object(flags, backend, &alias, &directory.join("alias.o"));
                host_gcc(&directory, &["alias.o", "main.c", "-o", "aliased"]);
                assert_eq!(printed(&directory, "aliased"), "23 23 7\n", "{what}");
                let mut shared = flags.to_vec();
                shared.push("-fPIC");
                object(&shared, backend, &library, &directory.join("library.o"));
                host_gcc(
                    &directory,
                    &["-shared", "library.o", "-o", "libreplaced.so"],
                );
                host_gcc(
                    &directory,
                    &["program.c", "-L.", "-lreplaced", "-o", "program"],
                );
                assert_eq!(printed(&directory, "program"), "24 24 6\n", "{what}");
                // The compiler linking the library itself (`-shared`)
                // makes its definitions interposable without `-fpic`: the
                // LLVM back end reaches `data` through the GOT, and the
                // optimizer folds no read of it. The native back end's
                // executable code reaches it PC-relative and does not link
                // into a library at any setting, as GCC's and Clang's does
                // not.
                let linked = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                    .args([
                        "--target=x86_64-unknown-linux-gnu",
                        "-w",
                        "--backend",
                        backend,
                        "-shared",
                    ])
                    .args(flags)
                    .arg(&library)
                    .arg("-o")
                    .arg(directory.join("libreplaced.so"))
                    .output()
                    .unwrap();
                if backend == "native" {
                    assert!(
                        String::from_utf8_lossy(&linked.stderr).contains("recompile with -fPIC"),
                        "{what} -shared: {linked:?}"
                    );
                    continue;
                }
                assert!(
                    linked.status.success(),
                    "{what} -shared: {}",
                    String::from_utf8_lossy(&linked.stderr)
                );
                host_gcc(
                    &directory,
                    &["program.c", "-L.", "-lreplaced", "-o", "program"],
                );
                assert_eq!(
                    printed(&directory, "program"),
                    "24 24 6\n",
                    "{what} -shared"
                );
            }
        }
        // The loads the optimizer may fold are folded: the internal and the
        // hidden constant.
        for (flags, source, folded) in [
            (&["--passes=gvn"][..], &alias, "iconst.i32 7"),
            (&["--passes=gvn", "-fPIC"], &library, "iconst.i32 6"),
        ] {
            let ir = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(["--target=x86_64-unknown-linux-gnu", "-w", "--emit=ir"])
                .args(flags)
                .arg(source)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&ir.stdout);
            assert!(text.contains(folded), "{text}");
            assert_eq!(text.matches("load.i32").count(), 1, "{text}");
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// `__builtin_constant_p` never evaluates its operand, with or without
    /// the optimizer: a loop on a null pointer in a statement expression
    /// does not run, a `pure` function nothing defines is not called (the
    /// program links), and the size expression of a variably modified type
    /// does not increment. Such operands keep the front end's answer; GCC
    /// and Clang at `-O1` print the same line.
    #[test]
    fn a_constant_query_never_evaluates_its_operand() {
        const SOURCE: &str = "int printf(const char *, ...);
extern int nowhere(int) __attribute__((pure));
__attribute__((noinline)) int check(int *p) {
    return __builtin_constant_p(({ while (*p) {} 1; }));
}
int (*volatile indirect)(int *) = check;
__attribute__((noinline)) int divide(int x, int y) { return __builtin_constant_p(x / y); }
int main(void) {
    int a = 1;
    int r = __builtin_constant_p(sizeof *(int (*)[++a])0);
    printf(\"%d %d %d %d %d\\n\", indirect(0), __builtin_constant_p(nowhere(123)), r, a,
           divide(1, 0));
    return 0;
}
";
        for identity in ["clang", "gcc"] {
            let identity = format!("--compiler-identity={identity}");
            for flags in [
                &["--opt=none"][..],
                &["--opt=bcc"],
                &["--opt=bcc", "--opt-bisect-limit=0"],
                &["--passes=inline,fold"],
            ] {
                let mut flags = flags.to_vec();
                flags.push(&identity);
                let mut arguments = flags.clone();
                arguments.push("--interpret");
                let interpreted = bcc(&arguments, SOURCE);
                assert_eq!(
                    interpreted.status.code(),
                    Some(0),
                    "{flags:?} {interpreted:?}"
                );
                assert_eq!(
                    String::from_utf8_lossy(&interpreted.stdout),
                    "0 0 0 1 0\n",
                    "{flags:?}"
                );
                for (what, printed) in compiled("unevaluated", &flags, SOURCE) {
                    assert_eq!(printed, "0 0 0 1 0\n", "{what}");
                }
            }
        }
    }

    /// A `weakref` object's address may be null, so reading it is no
    /// speculatable query operand: with `missing` undefined, the program
    /// reads `x` only behind `if (&x)` and exits 0, interpreted and
    /// compiled, optimized or not.
    #[test]
    fn a_weak_reference_is_not_read_for_a_query() {
        const SOURCE: &str = "static int x __attribute__((weakref(\"missing\")));
__attribute__((noinline)) int check(void) {
    int q = __builtin_constant_p(x);
    if (&x)
        return q + x;
    return q;
}
int main(void) { return check(); }
";
        for flags in [&["--opt=none"][..], &["--passes=gvn"], &["--opt=bcc"]] {
            let mut arguments = flags.to_vec();
            arguments.push("--interpret");
            let interpreted = bcc(&arguments, SOURCE);
            assert_eq!(
                interpreted.status.code(),
                Some(0),
                "{flags:?} {interpreted:?}"
            );
            for (what, printed) in compiled("weakref", flags, SOURCE) {
                assert_eq!(printed, "", "{what}");
            }
        }
    }

    /// A query of a division by a constant is answered late exactly when
    /// the division cannot trap: not by 0, and for a signed division not by
    /// -1, after the usual arithmetic conversions. Every pairing of the
    /// dividend's and the divisor's integer type with each divisor lowers
    /// without the lowering's check failing (a debug build panics on a
    /// disagreement), and runs. Optimized, one query per pairing is true:
    /// `x % 1`, which folds to 0.
    #[test]
    fn a_query_of_a_division_by_any_constant_lowers() {
        use std::fmt::Write as _;

        const TYPES: [&str; 12] = [
            "signed char",
            "unsigned char",
            "short",
            "unsigned short",
            "int",
            "unsigned",
            "long",
            "unsigned long",
            "long long",
            "unsigned long long",
            "__int128",
            "unsigned __int128",
        ];
        const DIVISORS: [&str; 6] = ["0", "1", "-1", "2", "-2", "-1U"];
        let mut source = String::from("int printf(const char *, ...);\n");
        let mut calls = String::new();
        for (dividend, dividend_type) in TYPES.iter().enumerate() {
            for (divisor_index, divisor_type) in TYPES.iter().enumerate() {
                for (constant_index, constant) in DIVISORS.iter().enumerate() {
                    let name = format!("q{dividend}_{divisor_index}_{constant_index}");
                    writeln!(
                        source,
                        "__attribute__((noinline)) int {name}({dividend_type} x) {{ return \
                         __builtin_constant_p(x / ({divisor_type})({constant})) + \
                         __builtin_constant_p(x % ({divisor_type})({constant})); }}"
                    )
                    .unwrap();
                    writeln!(calls, "    sum += {name}(*volatile_seven);").unwrap();
                }
            }
        }
        write!(
            source,
            "static int seven = 7;\nint *volatile volatile_seven = &seven;\nint main(void) {{\n    \
             int sum = 0;\n{calls}    printf(\"%d\\n\", sum);\n    return 0;\n}}\n"
        )
        .unwrap();
        // Too long for an `--input` argument.
        let path = std::env::temp_dir().join(format!("folds-divisions-{}.c", std::process::id()));
        std::fs::write(&path, source).unwrap();
        for (flags, printed) in [(&["--opt=none"][..], "0\n"), (&["--opt=bcc"], "144\n")] {
            let interpreted = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(["--target=x86_64-unknown-linux-gnu", "-w", "--interpret"])
                .args(flags)
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(
                interpreted.status.code(),
                Some(0),
                "{flags:?} {interpreted:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&interpreted.stdout),
                printed,
                "{flags:?}"
            );
        }
        std::fs::remove_file(&path).unwrap();
    }

    /// Closing a query folds what its answer decides through a join: the
    /// call in the arm the answer drops and the call behind the join's
    /// value, zero once that arm is gone, are both removed, so the program
    /// links with `missing` undefined, as it does unoptimized and with GCC
    /// and Clang.
    #[test]
    fn closing_a_query_removes_the_calls_its_answer_decides() {
        const SOURCE: &str = "int missing(void);
__attribute__((noinline)) int f(int x) {
    if (__builtin_constant_p(x) ? missing() : 0)
        return missing();
    return 0;
}
int *volatile p;
int main(void) { int v = 3; p = &v; return f(*p); }
";
        let ir = bcc(&["--opt=bcc", "--emit=ir"], SOURCE);
        assert!(ir.status.success(), "{ir:?}");
        let text = String::from_utf8_lossy(&ir.stdout);
        assert!(!text.contains("call @missing"), "{text}");
        for flags in [&["--opt=none"][..], &["--opt=bcc"]] {
            for (what, printed) in compiled("join", flags, SOURCE) {
                assert_eq!(printed, "", "{what}");
            }
        }
    }

    /// Closing a query removes only the code its answer cut off: the call
    /// `fold` left unreachable stays when no `simplify-cfg` runs, whether
    /// the pass list leaves it out or the bisect limit stops it, as it does
    /// in a function without a query.
    #[test]
    fn closing_a_query_leaves_other_unreachable_code() {
        const QUERY: &str = "void dead(void);
int f(int x) { if (x * 0) dead(); return __builtin_constant_p(x); }
";
        const PLAIN: &str = "void dead(void);
int f(int x) { if (x * 0) dead(); return 0; }
";
        // Three rewrites are `fold`'s: `x * 0`, the comparison and the
        // branch.
        for flags in [
            &["--passes=fold"][..],
            &["--opt=bcc", "--opt-bisect-limit=3"],
        ] {
            for source in [QUERY, PLAIN] {
                let mut arguments = flags.to_vec();
                arguments.push("--emit=ir");
                let ir = bcc(&arguments, source);
                assert!(ir.status.success(), "{ir:?}");
                let text = String::from_utf8_lossy(&ir.stdout);
                assert!(text.contains("call @dead"), "{flags:?}: {text}");
            }
        }
    }

    /// Closing a query that cuts off the block defining a value keeps the
    /// IR valid where a block `fold` left unreachable still uses it: the
    /// `bar` arm, dead because `x * 0` is 0, jumps to the join that adds the
    /// `foo` result, which the answer cuts off.
    #[test]
    fn closing_a_query_keeps_unreachable_uses_valid() {
        const SOURCE: &str = "int add(int, int), foo(void), bar(void), baz(void);
__attribute__((noinline)) int f(int x) {
    return __builtin_constant_p(x) ? add(foo(), x * 0 ? bar() : baz()) : 0;
}
int main(void) { return f(7); }
";
        for flags in [
            &["--passes=fold"][..],
            &["--opt=bcc", "--opt-bisect-limit=3"],
            &["--opt=bcc", "--opt-bisect-limit=4"],
            &["--opt=bcc"],
        ] {
            let mut arguments = flags.to_vec();
            arguments.push("--interpret");
            let run = bcc(&arguments, SOURCE);
            assert_eq!(run.status.code(), Some(0), "{flags:?}: {run:?}");
        }
    }

    /// An answer decides a join two joins up: both edges into the outer
    /// join pass 0, so the call it guards goes and the program links with
    /// `missing` undefined, as with GCC and Clang.
    #[test]
    fn closing_a_query_decides_a_join_below_a_join() {
        const SOURCE: &str = "int missing(void);
volatile int seen;
__attribute__((noinline)) int f(int x, int b) {
    int q;
    if (b) {
        seen = 1;
        q = __builtin_constant_p(x) ? missing() : 0;
        seen = 3;
    } else {
        seen = 2;
        q = 0;
    }
    if (q) return missing();
    return 0;
}
int *volatile p;
int main(void) { int v = 1; p = &v; return f(*p, *p); }
";
        let ir = bcc(&["--opt=bcc", "--emit=ir"], SOURCE);
        assert!(ir.status.success(), "{ir:?}");
        let text = String::from_utf8_lossy(&ir.stdout);
        assert!(!text.contains("call @missing"), "{text}");
        for (what, printed) in compiled("chain", &["--opt=bcc"], SOURCE) {
            assert_eq!(printed, "", "{what}");
        }
    }

    /// Which operands the optimizer is asked about, each in a function
    /// inlined with a constant: arithmetic on parameters, the unit's own
    /// objects and their members is answered late (1); an operand whose
    /// evaluation could be observed or could fail keeps the front end's
    /// zero, where GCC 13 and Clang 23 at `-O1` answer one for all of the
    /// second line but the `pure` call (GCC: 0) and the object another
    /// unit defines (both: 0).
    #[test]
    fn only_speculatable_operands_are_answered_late() {
        const SOURCE: &str = "int printf(const char *, ...);
static __attribute__((pure, noinline)) int sq(int v) { return v * v; }
static const int own = 4;
extern const int elsewhere;
struct pair { int a, b; };
#define Q(name, expr) static inline int name(int x) { return __builtin_constant_p(expr); }
Q(q_plain, x * 2 + 1)
Q(q_compare, (x < 3) | !x)
Q(q_cast, (long)x << 2)
Q(q_comma, (x, x + 1))
Q(q_constant_divisor, x / 3 + x % 5)
Q(q_static, own + x)
static inline int q_member(int x) { struct pair s = { x, 2 }; return __builtin_constant_p(s.a); }
static inline int q_float(double x) { return __builtin_constant_p(x); }
Q(q_call, sq(x))
Q(q_conditional, x ? 3 : 4)
Q(q_and, x && 1)
Q(q_divide, 100 / x)
Q(q_extern, elsewhere + x)
Q(q_statement, ({ x + 1; }))
Q(q_expect, __builtin_expect(x, 1))
static inline int q_load(const int *p) { return __builtin_constant_p(*p); }
static inline int q_index(int x) { int a[2] = { x, 2 }; return __builtin_constant_p(a[0]); }
int main(void) {
    int local = 7;
    printf(\"%d%d%d%d%d%d%d%d\\n\", q_plain(3), q_compare(3), q_cast(3), q_comma(3),
           q_constant_divisor(3), q_static(3), q_member(3), q_float(2.0));
    printf(\"%d%d%d%d%d%d%d%d%d\\n\", q_call(3), q_conditional(3), q_and(3), q_divide(5),
           q_extern(3), q_statement(3), q_expect(3), q_load(&local), q_index(3));
    return 0;
}
";
        for identity in ["clang", "gcc"] {
            let identity = format!("--compiler-identity={identity}");
            for (opt, expected) in [
                ("--opt=none", "00000000\n000000000\n"),
                ("--opt=bcc", "11111111\n000000000\n"),
            ] {
                let flags = [identity.as_str(), opt];
                let interpreted = bcc(&[flags[0], flags[1], "--interpret"], SOURCE);
                assert_eq!(
                    interpreted.status.code(),
                    Some(0),
                    "{flags:?} {interpreted:?}"
                );
                assert_eq!(
                    String::from_utf8_lossy(&interpreted.stdout),
                    expected,
                    "{flags:?}"
                );
            }
        }
        // Where floating exceptions are observable, a floating operand is
        // not computed for the query either.
        for flag in ["-ftrapping-math", "-fsignaling-nans"] {
            let interpreted = bcc(&["--opt=bcc", flag, "--interpret"], SOURCE);
            assert_eq!(
                String::from_utf8_lossy(&interpreted.stdout),
                "11111110\n000000000\n",
                "{flag}"
            );
        }
    }

    /// Closing the queries is lowering, not a rewrite: with no rewrite
    /// allowed, or with a pass list that folds nothing, the answer is
    /// zero and `x * 0`, which no answer decides, is still computed.
    #[test]
    fn closing_a_query_is_not_an_uncounted_optimization() {
        const SOURCE: &str = "int g(int x) { return __builtin_constant_p(x) + x * 0; }\n";
        for flags in [
            &["--opt-bisect-limit=0"][..],
            &["--passes=gvn"],
            &["--passes=licm"],
        ] {
            let mut arguments = flags.to_vec();
            arguments.extend(["--time-passes", "--emit=ir"]);
            let output = bcc(&arguments, SOURCE);
            assert!(output.status.success(), "{output:?}");
            let text = String::from_utf8_lossy(&output.stdout);
            let report = String::from_utf8_lossy(&output.stderr);
            assert!(report.contains(" 0 rewrites"), "{flags:?}: {report}");
            assert!(!text.contains("is_constant"), "{flags:?}: {text}");
            assert!(text.contains("imul.i32"), "{flags:?}: {text}");
        }
        // The pipeline folds the product itself, and counts it.
        let output = bcc(&["--opt=bcc", "--time-passes", "--emit=ir"], SOURCE);
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(!text.contains("imul.i32"), "{text}");
        assert!(!String::from_utf8_lossy(&output.stderr).contains(", 0 rewrites"));
    }

    /// The floating exception flags are the program's to read under
    /// `#pragma STDC FENV_ACCESS ON` or `-ftrapping-math`: a comparison the
    /// program skips raises nothing (`spec`), and one it runs on a
    /// signaling NaN raises invalid (`pair`), optimized or not. Clang at
    /// `-O1` prints the same line under either.
    #[test]
    fn floating_exceptions_are_kept_where_the_program_may_read_them() {
        // The functions alone, for the IR checks below, which read no
        // header: the test compiles for Linux on every host, and a Windows
        // host has no Linux `<fenv.h>` or `<stdio.h>` to read.
        const FUNCTIONS: &str = "volatile double q = __builtin_nans(\"\");
__attribute__((noinline)) int spec(int b, double x) { return b && x < 1.; }
__attribute__((noinline)) int pair(double x, double y) { return x < y && x > y; }
";
        let program = format!(
            "#include <fenv.h>
#include <stdio.h>
{FUNCTIONS}int main(void) {{
    feclearexcept(FE_INVALID);
    int a = spec(0, q), ea = !!fetestexcept(FE_INVALID);
    feclearexcept(FE_INVALID);
    int b = pair(q, 0), eb = !!fetestexcept(FE_INVALID);
    printf(\"%d %d %d %d\\n\", a, ea, b, eb);
    return 0;
}}
"
        );
        let pragma = format!("#pragma STDC FENV_ACCESS ON\n{program}");
        for (source, mode) in [
            (pragma.as_str(), &[][..]),
            (program.as_str(), &["-ftrapping-math"]),
            (program.as_str(), &["-fsignaling-nans"]),
            (pragma.as_str(), &["--compiler-identity=gcc"]),
        ] {
            for opt in ["--opt=none", "--opt=bcc"] {
                let mut flags = mode.to_vec();
                flags.extend([opt, "-lm"]);
                for (what, printed) in compiled("fenv", &flags, source) {
                    assert_eq!(printed, "0 0 0 1\n", "{what}");
                }
            }
        }
        // Without either, the flags are not observable and both rewrites
        // happen: no comparison is left in `pair`.
        let ir = bcc(&["--opt=bcc", "--emit=ir"], FUNCTIONS);
        assert!(ir.status.success(), "{ir:?}");
        let text = String::from_utf8_lossy(&ir.stdout);
        assert_eq!(text.matches("fcmp.f64").count(), 1, "{text}");
        let pragma = format!("#pragma STDC FENV_ACCESS ON\n{FUNCTIONS}");
        let ir = bcc(&["--opt=bcc", "--emit=ir"], &pragma);
        assert!(ir.status.success(), "{ir:?}");
        let text = String::from_utf8_lossy(&ir.stdout);
        assert_eq!(text.matches("fcmp.f64").count(), 3, "{text}");
    }

    const FOLDS: &str = r"/* Each call of `removed` is in a branch an optimizing compiler decides
   without knowing the operands; nothing defines the function. */
double fabs(double);
float fabsf(float);
void removed(void);
void absolute(double x, float y) {
    if (fabs(x) < 0.0) removed();
    if (0.0f > fabsf(y)) removed();
    if (!(fabs(x) < -0.0)) ; else removed();
}
void integer_pairs(int x, int y) {
    if ((x == y) && (x != y)) removed();
    if ((x < y) && (x > y)) removed();
    if ((x < y) && (y < x)) removed();
    if ((x == y) || (x != y)) ; else removed();
    if ((x >= y) || (x < y)) ; else removed();
    if ((x <= y) || (y < x)) ; else removed();
}
void unsigned_pairs(unsigned x, unsigned y) {
    if ((x < y) && (x > y)) removed();
    if ((x <= y) || (y < x)) ; else removed();
    if (x < 0u) removed();
}
void floating_pairs(float x, float y) {
    if ((x == y) && (x != y)) removed();
    if ((x < y) && (x > y)) removed();
    if ((x < y) && (y < x)) removed();
    if ((x == y) || (x != y)) ; else removed();
    if (__builtin_isunordered(x, y) || (x >= y) || (x < y)) ; else removed();
    if (__builtin_isunordered(y, x) || (x <= y) || (y < x)) ; else removed();
    if (__builtin_isunordered(x, y) || !__builtin_isunordered(x, y)) ; else removed();
}
void shifts(unsigned x, int s) {
    if (x >> 0 != x) removed();
    if (x << 0 != x) removed();
    if (0 << x != 0) removed();
    if (0 >> x != 0) removed();
    if (-1 >> x != -1) removed();
    if (~0 >> x != ~0) removed();
    if (0 << s != 0) removed();
    if (0 >> s != 0) removed();
}
void guarded(int v) {
    if (!(v <= 0 || ((unsigned long) (unsigned) (v - 1) < 4294967295u))) removed();
}
const double not_a_number = 1.0 / 0.0 - 1.0 / 0.0;
double one = 1.0;
void constant_nan(void) {
    if (not_a_number == not_a_number) removed();
    if (not_a_number != one) one = 1.0; else removed();
    if (not_a_number < one) removed();
    if (not_a_number > one) removed();
    if (not_a_number <= one) removed();
    if (not_a_number >= one) removed();
    if (not_a_number == one) removed();
}
volatile int input = 9;
int main(void) {
    absolute(input, input);
    integer_pairs(input, 2);
    unsigned_pairs(input, 2);
    floating_pairs(input, 2);
    shifts(input, input);
    guarded(input);
    constant_nan();
    return 0;
}
";

    const VALUES: &str = r#"/* The same expressions with operands the compiler cannot know, printed:
   every level must print what the unoptimized program prints. */
int printf(const char *, ...);
double fabs(double);
volatile double doubles[] = {0.0, -0.0, 1.5, -1.5, 1.0 / 0.0, -1.0 / 0.0, 0.0 / 0.0};
volatile int integers[] = {0, 1, -1, 2, -4, 2147483647, -2147483647 - 1, 31, 32, 33};
static int floating(double x, double y) {
    int r = 0;
    r |= (fabs(x) < 0.0) << 0;
    r |= (fabs(x) >= 0.0) << 1;
    r |= (x < y && x > y) << 2;
    r |= (x <= y || x > y) << 3;
    r |= (x == y || x != y) << 4;
    r |= (x == y && x != y) << 5;
    r |= (!(x < y)) << 6;
    r |= (__builtin_isunordered(x, y) || x >= y || x < y) << 7;
    r |= (x < y || x >= y) << 8;
    r |= (x <= y && x != y) << 9;
    r |= (x <= y && y <= x) << 10;
    r |= (x != x) << 11;
    r |= (fabs(x) <= 0.0) << 12;
    r |= (0.0 / 0.0 != x) << 13;
    r |= (x < 0.0 / 0.0) << 14;
    return r;
}
static int integer(int x, int y) {
    unsigned ux = x, uy = y;
    int r = 0;
    r |= (x < y && x > y) << 0;
    r |= (x <= y || y < x) << 1;
    r |= (x <= y && x != y) << 2;
    r |= (ux <= uy && ux != uy) << 3;
    r |= (x <= y && ux >= uy) << 4;
    r |= (x <= 0 || (unsigned long) (unsigned) (x - (x > -2147483647)) < 4294967295u) << 5;
    r |= (ux > 0) << 6;
    r |= (ux >= 4294967295u) << 7;
    r |= ((unsigned long) ux > 4294967295ul) << 8;
    r |= ((long) ux < -1) << 9;
    r |= (x / 2 + 5 == 3) << 10;
    r |= (ux - 7 != 4294967289u) << 11;
    r |= (x != 0 && ux <= 9) << 12;
    r |= ((0 << (ux & 31)) != 0) << 13;
    r |= ((-1 >> (ux & 31)) != -1) << 14;
    r |= (x == y || x < y) << 15;
    return r;
}
int main(void) {
    for (unsigned i = 0; i < sizeof doubles / sizeof doubles[0]; i++) {
        for (unsigned j = 0; j < sizeof doubles / sizeof doubles[0]; j++)
            printf(" %x", floating(doubles[i], doubles[j]));
        printf("\n");
    }
    for (unsigned i = 0; i < sizeof integers / sizeof integers[0]; i++) {
        for (unsigned j = 0; j < sizeof integers / sizeof integers[0]; j++)
            printf(" %x", integer(integers[i], integers[j]));
        printf("\n");
    }
    return 0;
}
"#;

    const VALUES_EXPECTED: &str = r" 35da 35da 339a 31da 339a 31da 30d2
 35da 35da 339a 31da 339a 31da 30d2
 21da 21da 25da 21da 239a 21da 20d2
 239a 239a 239a 25da 239a 21da 20d2
 21da 21da 21da 21da 25da 21da 20d2
 239a 239a 239a 239a 239a 25da 20d2
 28d0 28d0 28d0 28d0 28d0 28d0 28d0
 8032 802e 2a 802e 2a 802e 2a 802e 802e 802e
 1862 9872 186a 986e 186a 986e 186a 986e 986e 986e
 88f6 88f6 88f2 88f6 8e2 88f6 8e2 88f6 88f6 88f6
 1862 1862 186a 9872 186a 986e 186a 986e 986e 986e
 8c76 8c76 8c6e 8c76 8c72 8c76 c62 8c76 8c76 8c76
 862 862 86a 862 86a 8872 86a 862 862 862
 8876 8876 886e 8876 886e 8876 8872 8876 8876 8876
 862 862 86a 862 86a 886e 86a 8872 886e 886e
 862 862 86a 862 86a 886e 86a 862 8872 886e
 862 862 86a 862 86a 886e 86a 862 862 8872
";

    const LOOPS: &str = r#"int printf(const char *, ...);
static inline int spin(int x) { int n = 0; while (!__builtin_constant_p(x)) { n++; if (n > 100) return n; } return -1; }
static inline int spin_for(int x) { int n = 0; for (;!__builtin_constant_p(x);) { n++; if (n > 100) return n; } return -2; }
static inline int spin_do(int x) { int n = 0; do { n++; if (n > 100) return n; } while (!__builtin_constant_p(x)); return -3; }
static inline int never(int x) { int n = 0; while (__builtin_constant_p(x)) { n++; if (n > 100) return n; } return -4; }
static inline int cond_if(int x) { if (!__builtin_constant_p(x)) return 5; return -5; }
static inline int tern(int x) { return !__builtin_constant_p(x) ? 6 : -6; }
static inline int and_or(int x) { return (__builtin_constant_p(x) || 0) + 2 * (__builtin_constant_p(x) && 1); }
volatile int v = 1;
int main(void) {
    printf("%d %d %d %d %d %d %d\n", spin(1), spin_for(1), spin_do(1), never(1), cond_if(1), tern(1), and_or(1));
    printf("%d %d %d %d %d %d %d\n", spin(v), spin_for(v), spin_do(v), never(v), cond_if(v), tern(v), and_or(v));
    return 0;
}
"#;

    const BCP: &str = r#"int printf(const char *, ...);
static inline int probe(int x) { return __builtin_constant_p(x); }
static inline int probe_sum(int x) { return __builtin_constant_p(x + 1); }
static inline int probe_side(int x) { return __builtin_constant_p(x++); }
static inline int probe_pointer(const char *p) { return __builtin_constant_p(p); }
static inline int probe_double(double x) { return __builtin_constant_p(x); }
static int unknown(int x) { return __builtin_constant_p(x); }
int (*volatile indirect)(int) = unknown;
int global;
int main(void) {
    int size = sizeof(int);
    int r = 0;
    r |= __builtin_constant_p(size) << 0;
    r |= probe(1) << 1;
    r |= probe_sum(1) << 2;
    r |= probe_side(1) << 3;
    r |= probe_pointer("hi") << 4;
    r |= __builtin_constant_p(global) << 5;
    r |= indirect(1) << 6;
    r |= !__builtin_constant_p(size) << 7;
    r |= (__builtin_constant_p(size) ? 1 : 0) << 8;
    int a[__builtin_constant_p(size) + 1];
    r |= (int)(sizeof a / sizeof a[0]) << 9;
    r |= probe_double(1.5) << 11;
    if (__builtin_constant_p(size) && size == 4) r |= 1 << 12;
    switch (__builtin_constant_p(size)) { case 1: r |= 1 << 13; break; default: break; }
    while (!__builtin_constant_p(size)) { r |= 1 << 14; break; }
    printf("%d\n", r);
    return 0;
}
"#;
}
