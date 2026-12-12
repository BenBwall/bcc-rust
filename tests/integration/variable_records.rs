//! GNU structures and unions with members of variable size under the GCC
//! identity, on every back end: the IR interpreter (unoptimized and with
//! bcc's optimizer), LLVM at `-O0` and `-O2`, and the native back end.
//! `tests/fixtures/programs/variable_records.c` prints what GCC prints.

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

    /// One block of output per call of `run`, for 3 and 2, 1 and 5, and 8
    /// and 1 elements, then one per call of `aligned` and of `bitfields`.
    const EXPECTED: &str = concat!(
        "value 20 41\n",
        "S 48 4 16 24 40\nidx 12 32\ncopy 1 2 3 14 0.25 932744692\ndiff 2 48\n",
        "O 168 56 64 160 14 9 77\nU 16 8\nT 12 12\nTD 16 4\nva 5 12 6 99 20 8\nloop 642\n",
        "P 5 5 17 99 4470\n48\n",
        "S 64 4 8 16 56\nidx 4 32\ncopy 1 2 3 0 1 1534126\ndiff 2 64\n",
        "O 216 72 80 208 0 9 77\nU 40 8\nT 4 4\nTD 16 4\nva 5 10 6 99 20 8\nloop 642\n",
        "P 3 5 17 99 4470\n64\n",
        "S 56 4 36 40 48\nidx 32 40\ncopy 1 2 3 49 0 2133126390\ndiff 2 56\n",
        "O 192 64 72 184 49 9 77\nU 8 8\nT 32 32\nTD 24 8\nva 5 17 6 99 20 8\nloop 642\n",
        "P 10 5 17 99 4470\n56\n",
        // `aligned` and packing after members of variable size, for 1, 3
        // and 6 elements.
        "A1 32 8 11\nA2 4 2 12\nA3 32 16 16 13\nA4 8 2 -2 14 1430862904\n",
        "A5 16 4 12 55 5 15\nA6 5 4 16\nA7 10 2 2 17\n",
        "A1 32 8 11\nA2 6 4 12\nA3 32 16 16 13\nA4 8 4 -2 14 5958200\n",
        "A5 32 4 20 55 5 15\nA6 5 4 16\nA7 12 2 4 17\n",
        "A1 32 8 11\nA2 8 6 12\nA3 32 16 16 13\nA4 8 7 -2 14 200\n",
        "A5 48 8 36 55 5 15\nA6 9 8 16\nA7 14 2 6 17\n",
        // Bit-fields with explicit alignment after members of variable size,
        // for 1, 3 and 6 elements.
        "B1 16 8 9 1820967390 3 1\nB2 8 4 4 3348480957 -1 200 2\nB3 18 1 17 3 3\n",
        "B4 16 8 9 3314426916 2 -7 5 4\nB5 16 8 9 266668192 -3 5\nB6 16 16 5 3264938205 9 6\n",
        "B7 17 1 16 7 7\nB8 3 1 2 39 8\nB9 4 2 3 4039 2 -60 9\nB10 4 4 2 1271 1 10\nB11 6 2\n",
        "B1 16 8 9 1820967390 3 1\nB2 8 4 6 12422909 -1 200 2\nB3 18 1 17 3 3\n",
        "B4 16 8 9 3314426916 2 -7 5 4\nB5 16 8 9 266668192 -3 5\nB6 16 16 5 3264938205 9 6\n",
        "B7 17 1 16 7 7\nB8 5 1 4 39 8\nB9 6 2 5 4039 2 -60 9\nB10 8 4 4 1221431 1 10\nB11 6 2\n",
        "B1 16 8 9 1820967390 3 1\nB2 12 4 10 206362319 -1 200 2\nB3 18 1 17 3 3\n",
        "B4 24 8 17 2898999716 2 -7 5 4\nB5 16 8 9 266668192 -3 5\nB6 16 16 9 3830445917 9 6\n",
        "B7 17 1 16 7 7\nB8 9 1 8 969 8\nB9 10 2 9 61699 2 -60 9\nB10 8 4 7 41 1 10\nB11 6 2\n",
    );

    #[test]
    fn variable_records_match_gcc_on_every_back_end() {
        // Windows targets lay records out as Microsoft does, which has no
        // run-time form here.
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the fixture runs on an x86-64 Linux host");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/variable_records.c");
        let source = source.to_str().unwrap();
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
            assert_eq!(text(&output.stdout), EXPECTED, "{mode:?}");
        }
        for mode in [&["-O0"][..], &["-O2"], &["--backend=native"]] {
            let executable = temporary("records.exe");
            let built =
                bcc(&[&[GCC, source, "-o", executable.to_str().unwrap()][..], mode].concat());
            assert!(built.status.success(), "{mode:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{mode:?}");
            assert_eq!(text(&run.stdout), EXPECTED, "{mode:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// Records with members of variable size that a type name or a
    /// parameter's type defines: their bounds are evaluated where the type
    /// name is evaluated, and on entry to the function, nested or not.
    /// `tests/fixtures/programs/variable_record_sites.c` says what GCC 15
    /// prints.
    #[test]
    fn variable_records_in_type_names_and_parameters_match_gcc() {
        run_everywhere("variable_record_sites.c", "2 2 12 7 33 4433\n");
    }

    /// Such a record's member bounds are evaluated before the bounds of the
    /// declarator around it, in the order they are written, as GCC does.
    #[test]
    fn variable_record_bounds_are_evaluated_in_written_order() {
        run_everywhere(
            "variable_record_order.c",
            concat!(
                "sizeof 12\ncast 12\nliteral 12\ntypeof 123\nnested 123\n",
                "parameter 49\nmembers 56\n36 1\n"
            ),
        );
    }

    /// Records whose definition no evaluation reaches are laid out before
    /// the statement or declaration around them, and a type name in a
    /// member's type gives the record its bounds, as GCC does.
    /// `tests/fixtures/programs/variable_record_layouts.c` says what GCC 13
    /// prints.
    #[test]
    fn unevaluated_records_are_laid_out_as_gcc_lays_them_out() {
        run_everywhere(
            "variable_record_layouts.c",
            concat!(
                "typeof member 1\ntypeof member order 123\ntypeof member array 1234\n",
                "typeof pointer member 23\nnested typeof member 12\ntypedef member 1\n",
                "sizeof pointer 1\nsizeof cast 1\nsizeof pointer to array 1\nalignof 1\n",
                "typeof sizeof 1\nnested sizeof pointer 12\nprototype 1\n",
                "prototype reads a local 3\nprototype in a member 134\nnot reached 0\n0 1\n",
            ),
        );
    }

    /// A record defined in an operand code generation omits (a constant
    /// `&&` or `||` operand, an unselected `__builtin_choose_expr` arm, a
    /// constant `?:`'s other arm) is laid out before the statement, as GCC
    /// 13 lays it out; each of these shapes once crashed lowering
    /// (`variable_record_omitted_operands.c`).
    #[test]
    fn records_in_omitted_operands_are_laid_out_as_gcc_lays_them_out() {
        run_everywhere(
            "variable_record_omitted_operands.c",
            concat!(
                "and 1 0\nor 1 1\ndecided and 1 0\nnested sizeof 1 0\nalignof 1 0\n",
                "typeof 1 0\ncast 1 0\ncompound literal 1 0\nprototype 1 0\n",
                "statement expression 0 0\nvariable size 1 0\nchoose 1 0\n",
                "choose selected 1 8\ndeclaration 1 0\nconditional else 1 0\n",
                "conditional then 1 0\nconditional omitted 1 1\n",
                "conditional nested sizeof 1 0\ngeneric 1 0\nconstant_p 1 1\nif 0 0 0\n",
            ),
        );
    }

    /// A tag a skipped operand defines has its size afterwards, through a
    /// typedef, pointer arithmetic, an object and a nested block;
    /// `offsetof`'s record is laid out once before its statement wherever
    /// the call is; and a record in a statement expression inside `sizeof`
    /// is not, as GCC 13 does (`variable_record_late_layouts.c`). Each use
    /// of a later size once stopped with an internal error.
    #[test]
    fn records_are_laid_out_for_later_uses_and_offsetof() {
        run_everywhere(
            "variable_record_late_layouts.c",
            concat!(
                "tag 1 3\ntypedef 0 3\npointer 0 6\nobject 0 16\nblock 0 3\nor 2 3\n",
                "choose 3 3\noffsetof 1 3\noffsetof order 19 3\noffsetof first 1 1\n",
                "offsetof nested 12 1\noffsetof in sizeof 1 8\noffsetof in array 1 3\n",
                "offsetof skipped 1 0\noffsetof tag 4 3\n",
                "statement expression in sizeof 0 8\nstatement expression 1 8\ngoto 0 0\n",
            ),
        );
    }

    /// What bcc cannot lay out where GCC would is refused by name, never
    /// an internal error: a record whose size is read where nothing laid it
    /// out (GCC reads an indeterminate size), and a record no evaluation
    /// reaches whose bound runs a statement expression.
    #[test]
    fn records_bcc_cannot_lay_out_are_refused_by_name() {
        for (name, source, refusal) in
            [
                (
                    "dead.c",
                    "static int m(void) { return 3; }\nint main(void) {\n    goto a;\n    return \
                     0;\n    (void)(0 && sizeof(struct S { char a[m()]; } *));\na:\n    return \
                     (int)sizeof(struct S);\n}\n",
                    "a variable size read where no evaluation of its bounds reaches",
                ),
                (
                    "statement.c",
                    "static int m(void) { return 3; }\nint main(void) {\n    (void)sizeof(struct \
                     S { char a[({ int k = m(); k; })]; } *);\n    return (int)sizeof(struct \
                     S);\n}\n",
                    "whose size runs a statement expression",
                ),
                (
                    "omitted.c",
                    "static int m(void) { return 3; }\nint main(void) {\n    (void)(0 && \
                     sizeof(struct S { char a[({ int k = m(); k; })]; } *));\n    return 0;\n}\n",
                    "whose size runs a statement expression",
                ),
            ]
        {
            let input = temporary(name);
            std::fs::write(&input, source).unwrap();
            for mode in [&["--interpret"][..], &["--emit=ir"]] {
                let output = bcc(&[
                    &[
                        GCC,
                        "--target=x86_64-unknown-linux-gnu",
                        input.to_str().unwrap(),
                    ][..],
                    mode,
                ]
                .concat());
                let stderr = text(&output.stderr);
                assert!(!output.status.success(), "{name} {mode:?}: {stderr}");
                assert!(stderr.contains(refusal), "{name} {mode:?}: {stderr}");
                assert!(
                    !stderr.contains("internal error"),
                    "{name} {mode:?}: {stderr}"
                );
            }
            std::fs::remove_file(input).unwrap();
        }
    }

    /// Pins a known difference: the dimensions of one declarator are
    /// evaluated outermost first, where GCC evaluates the innermost first
    /// (`variable_record_dimensions.c`; `language-standards.md`).
    #[test]
    fn declarator_dimensions_are_evaluated_outermost_first() {
        run_everywhere("variable_record_dimensions.c", "123\n123\n");
    }

    /// A record in a prototype's parameter whose bound reads one of that
    /// prototype's parameters would be laid out where the parameter has no
    /// value (GCC reads an indeterminate one), so bcc refuses it by name.
    #[test]
    fn a_prototype_record_reading_its_parameters_is_refused() {
        let input = temporary("prototype.c");
        std::fs::write(
            &input,
            "int m(int);\nint main(void) {\n    void f(int n, struct { char a[m(n)]; } *p);\n    \
             return 0;\n}\n",
        )
        .unwrap();
        for mode in [&["--interpret"][..], &["--emit=ir"]] {
            let output = bcc(&[
                &[
                    GCC,
                    "--target=x86_64-unknown-linux-gnu",
                    input.to_str().unwrap(),
                ][..],
                mode,
            ]
            .concat());
            let stderr = text(&output.stderr);
            assert!(!output.status.success(), "{mode:?}: {stderr}");
            assert!(
                stderr.contains("in a prototype's parameter whose size reads a parameter"),
                "{mode:?}: {stderr}"
            );
            assert!(!stderr.contains("internal error"), "{mode:?}: {stderr}");
        }
        std::fs::remove_file(input).unwrap();
    }

    /// Runs the program `fixture` on every back end, expecting `expected`.
    fn run_everywhere(fixture: &str, expected: &str) {
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the fixture runs on an x86-64 Linux host");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(fixture);
        let source = source.to_str().unwrap();
        for mode in [
            &["--interpret", "--opt=none"][..],
            &["--interpret", "--opt=bcc"],
        ] {
            let output = bcc(&[&[GCC, source][..], mode].concat());
            assert_eq!(
                (output.status.code(), text(&output.stdout).as_str()),
                (Some(0), expected),
                "{mode:?}: {}",
                text(&output.stderr)
            );
        }
        for mode in [&["-O0"][..], &["-O2"], &["--backend=native"]] {
            let executable = temporary("sites.exe");
            let built =
                bcc(&[&[GCC, source, "-o", executable.to_str().unwrap()][..], mode].concat());
            assert!(built.status.success(), "{mode:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(
                (run.status.code(), text(&run.stdout).as_str()),
                (Some(0), expected),
                "{mode:?}"
            );
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// Microsoft record layout, on a Windows target or by `ms_struct`,
    /// keeps such a record unmodeled, refused by name rather than laid out
    /// as GCC would.
    #[test]
    fn microsoft_layout_refuses_variable_records() {
        for (target, record) in [
            (
                "--target=x86_64-w64-windows-gnu",
                "struct s { int a[n]; char c; }",
            ),
            (
                "--target=x86_64-unknown-linux-gnu",
                "struct __attribute__((ms_struct)) s { int a[n]; char c; }",
            ),
            (
                "--target=x86_64-unknown-linux-gnu",
                "struct s { int a[n]; char c; } __attribute__((ms_struct))",
            ),
        ] {
            let input = temporary("msvc.c");
            std::fs::write(
                &input,
                format!("int f(int n) {{ {record} s; s.c = 1; return s.c; }}\n"),
            )
            .unwrap();
            let output = bcc(&[GCC, target, "--emit=ir", input.to_str().unwrap()]);
            std::fs::remove_file(input).unwrap();
            assert!(!output.status.success(), "{record}");
            let stderr = text(&output.stderr);
            assert!(
                stderr.contains(
                    "structures with variably modified members in Microsoft record layout"
                ),
                "{record}: {stderr}"
            );
            assert!(!stderr.contains("internal error"), "{record}: {stderr}");
        }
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

    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-records-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
