//! GNU global register variables (`register long x asm("r12");` at file
//! scope) on every arm: `tests/fixtures/programs/global_register.c` prints
//! what `gcc -O0` and `gcc -O2` print, which
//! `global_register.expected` holds, in the interpreter and through LLVM
//! and the native back end, unoptimized and optimized. The program defines
//! a function before the declarations, assigns a variable in a callee, reads
//! one on both sides of a call, uses one in a `qsort` callback, and crosses
//! `longjmp` and a non-local goto.
//! With `global_register_other.c` a second translation unit assigns the
//! variables, compiled by bcc or by the host GCC.
//!
//! The programs run on x86-64 Linux; the refusals are checked everywhere.
//!
//! GNU extension: GCC manual, "Global Register Variables".
//! <https://gcc.gnu.org/onlinedocs/gcc/Global-Register-Variables.html>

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
    /// `%rbx` for the first variable, which only the native back end and
    /// the interpreter take.
    const RBX: &str = "-DR1=\"rbx\"";
    /// What the second translation unit's part of the program prints.
    const OTHER_UNIT: &str = "23 2\n";

    fn linux() -> bool {
        cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        ))
    }

    /// The program in `%r12` to `%r15`, which every arm implements.
    #[test]
    fn the_program_matches_gcc_on_every_arm() {
        if !linux() {
            eprintln!("skipping: the program runs on x86-64 Linux");
            return;
        }
        let source = fixture("global_register.c");
        let expected = expected();
        for flags in [
            &["--interpret", "--opt=none"][..],
            &["--interpret", "--opt=bcc"],
        ] {
            let output = bcc(&[&[GCC, &source][..], flags].concat());
            assert_eq!(output.status.code(), Some(0), "{flags:?}: {output:?}");
            assert_eq!(text(&output.stdout), expected, "{flags:?}");
        }
        for flags in [
            &["-O0"][..],
            &["-O1"],
            &["-O2"],
            &["--backend=llvm", "--opt=bcc"],
            &["--backend=llvm", "--opt=bcc", "--llvm-opt=O2"],
            &["--backend=native"],
            &["--backend=native", "--opt=bcc"],
            &["--backend=native", "-O2"],
        ] {
            assert_eq!(built_and_run(&[&source], flags), expected, "{flags:?}");
        }
    }

    /// The first variable in `%rbx`: the interpreter and the native back
    /// end run it, and the LLVM back end, which cannot reserve `%rbx`,
    /// refuses the module instead of allocating the register.
    #[test]
    fn rbx_runs_natively_and_llvm_refuses_it() {
        // The refusal needs no headers, so every host checks it.
        let unit = temporary("rbx.c");
        std::fs::write(
            &unit,
            "register long x asm(\"rbx\");\nlong f(void) { return x; }\n",
        )
        .unwrap();
        let refused = bcc(&[
            GCC,
            unit.to_str().unwrap(),
            "--target=x86_64-unknown-linux-gnu",
            "--emit=llvm",
        ]);
        std::fs::remove_file(unit).unwrap();
        assert!(!refused.status.success(), "{refused:?}");
        assert!(
            text(&refused.stderr).contains(
                "a global register variable in %rbx, which LLVM cannot reserve on x86-64"
            ),
            "{}",
            text(&refused.stderr)
        );
        if !linux() {
            return;
        }
        let source = fixture("global_register.c");
        let expected = expected();
        let output = bcc(&[GCC, RBX, &source, "--interpret"]);
        assert_eq!(text(&output.stdout), expected, "{output:?}");
        for flags in [
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"],
        ] {
            assert_eq!(built_and_run(&[RBX, &source], flags), expected, "{flags:?}");
        }
    }

    /// LLVM gets the registers reserved in every function, beside the
    /// command line's features, as Clang's `-ffixed-r12` does, and reads
    /// and writes them with assembly it cannot move: `llvm.read_register`
    /// would be taken after a call that follows it.
    #[test]
    fn llvm_reserves_the_registers_in_every_function() {
        let source = fixture("global_register.c");
        let output = bcc(&[
            GCC,
            &source,
            "--target=x86_64-unknown-linux-gnu",
            "-mavx",
            "--emit=llvm",
        ]);
        if !output.status.success() && text(&output.stderr).contains("setjmp.h") {
            eprintln!("skipping: no <setjmp.h> for the Linux target");
            return;
        }
        let llvm = text(&output.stdout);
        assert!(output.status.success(), "{}", text(&output.stderr));
        for expected in [
            "+avx,",
            "+reserve-r12,+reserve-r13,+reserve-r14,+reserve-r15\"",
            "call i64 asm sideeffect \"movq %r12, $0\", \"=r\"()",
            "call void asm sideeffect \"movq $0, %r12\", \"r\"(i64 ",
        ] {
            assert!(llvm.contains(expected), "{expected}\n{llvm}");
        }
        // Every defined function carries the reservation.
        let defined = llvm.matches("\ndefine ").count();
        let attributed = llvm
            .lines()
            .filter(|line| line.starts_with("define ") && line.contains(" #"))
            .count();
        assert!(defined > 5 && defined == attributed, "{llvm}");
        for line in llvm.lines().filter(|line| line.starts_with("attributes #")) {
            assert!(
                line.contains("+reserve-r12") || !line.contains("target-features"),
                "{line}"
            );
        }
    }

    /// Two translation units share the variables: both compiled by bcc
    /// through each back end, and each of them compiled by the host GCC
    /// with the other by bcc.
    #[test]
    fn a_second_translation_unit_shares_the_registers() {
        if !linux() {
            eprintln!("skipping: the program runs on x86-64 Linux");
            return;
        }
        let main = fixture("global_register.c");
        let other = fixture("global_register_other.c");
        let expected = format!("{}{OTHER_UNIT}", expected());
        for flags in [
            &["-O0"][..],
            &["-O2"],
            &["--backend=native"],
            &["--backend=native", "--opt=bcc"],
        ] {
            assert_eq!(
                built_and_run(&["-DOTHER_UNIT", &main, &other], flags),
                expected,
                "{flags:?}"
            );
        }
        let object = |compiler: Option<&[&str]>, source: &str| {
            let path = temporary("unit.o");
            let out = path.to_str().unwrap();
            let built = match compiler {
                | Some(flags) => bcc(&[
                    &[GCC, "-DOTHER_UNIT", RBX, source, "-c", "-o", out][..],
                    flags,
                ]
                .concat()),
                | None => Command::new("gcc")
                    .args(["-std=gnu17", "-O2", "-w", "-DOTHER_UNIT", RBX])
                    .args([source, "-c", "-o", out])
                    .output()
                    .unwrap(),
            };
            assert!(built.status.success(), "{source}: {}", text(&built.stderr));
            path
        };
        if !Command::new("gcc")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping the mixed program: no host GCC");
            return;
        }
        for flags in [
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"],
        ] {
            for (first, second) in [(Some(flags), None), (None, Some(flags))] {
                let units = [object(first, &main), object(second, &other)];
                let executable = temporary("mixed.exe");
                let linked = Command::new("gcc")
                    .args(&units)
                    .arg("-o")
                    .arg(&executable)
                    .output()
                    .unwrap();
                assert!(linked.status.success(), "{}", text(&linked.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(
                    text(&run.stdout),
                    expected,
                    "{flags:?}, bcc compiled the main unit: {}",
                    first.is_some()
                );
                for path in units.iter().chain([&executable]) {
                    std::fs::remove_file(path).unwrap();
                }
            }
        }
    }

    /// The host GCC prints the expected output at `-O0` and `-O2`, in
    /// `%r12` and in `%rbx`, so the fixture stays GCC's behaviour.
    #[test]
    fn the_expected_output_is_gccs() {
        if !linux() {
            return;
        }
        let source = fixture("global_register.c");
        for flags in [&["-O0"][..], &["-O2"], &["-O2", RBX]] {
            let executable = temporary("reference.exe");
            let built = Command::new("gcc")
                .args(["-std=gnu17", "-w"])
                .args(flags)
                .arg(&source)
                .arg("-o")
                .arg(&executable)
                .output();
            match built {
                | Ok(output) if output.status.success() => {},
                | _ => {
                    eprintln!("skipping: no host GCC builds the fixture");
                    return;
                },
            }
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(text(&run.stdout), expected(), "gcc {flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// WebAssembly has no such register, a call may change `%rax`, and
    /// Clang takes only the stack and frame pointers: each is refused at
    /// the declaration.
    #[test]
    fn unsupported_declarations_are_refused_by_name() {
        let refusal = "a global register variable other than an integer or a pointer in %rbx";
        for (source, flags, message) in [
            (
                "register long x __asm__(\"r12\");\n",
                &[GCC, "--target=wasm32-wasip1", "--emit=ir"][..],
                refusal,
            ),
            (
                "register long x __asm__(\"rax\");\n",
                &[GCC, "--target=x86_64-unknown-linux-gnu", "--emit=ir"],
                refusal,
            ),
            (
                "register double x __asm__(\"r12\");\n",
                &[GCC, "--target=x86_64-unknown-linux-gnu", "--emit=ir"],
                refusal,
            ),
            (
                "register long x __asm__(\"r12\");\n",
                &[
                    "--compiler-identity=clang",
                    "--target=x86_64-unknown-linux-gnu",
                    "--emit=ir",
                ],
                "register unsuitable for global register variables on this target",
            ),
        ] {
            let path = temporary("refused.c");
            std::fs::write(&path, source).unwrap();
            let output = bcc(&[&[path.to_str().unwrap()][..], flags].concat());
            assert!(!output.status.success(), "{source}{flags:?}");
            assert!(
                text(&output.stderr).contains(message),
                "{source}{flags:?}: {}",
                text(&output.stderr)
            );
            std::fs::remove_file(path).unwrap();
        }
    }

    /// A local register variable in a register a global register variable
    /// fixes is refused at its declaration under every back end: GCC keeps
    /// both in the register (a tied input, a byte-sized output and a
    /// nested function's capture each depend on it), which bcc does not
    /// implement.
    #[test]
    fn a_local_in_a_fixed_register_is_refused_under_every_back_end() {
        let refusal = "error: not yet supported by lowering: a local register variable in the \
                       register of a global register variable";
        for body in [
            "register long t asm(\"r12\") = 10; long in = 4; x = 10;
             asm volatile(\"addq %1, %0\" : \"=r\"(x) : \"r\"(t), \"0\"(in));",
            "register unsigned char t asm(\"r12\") = 0; x = 0x1234;
             asm volatile(\"incb %0\" : \"+r\"(t));",
            "register long t asm(\"r12\") = 10;
             __attribute__((noinline)) long read_t(void) { return t; }
             x = read_t();",
        ] {
            let path = temporary("local.c");
            let source =
                format!("register long x asm(\"r12\");\nint main(void) {{\n{body}\nreturn 0; }}\n");
            std::fs::write(&path, source).unwrap();
            let object = temporary("local.o");
            for flags in [
                &["--emit=ir"][..],
                &["--interpret"],
                &["--backend=llvm", "-c", "-o", object.to_str().unwrap()],
                &["--backend=native", "-c", "-o", object.to_str().unwrap()],
            ] {
                let output = bcc(&[
                    &[
                        GCC,
                        "--target=x86_64-unknown-linux-gnu",
                        path.to_str().unwrap(),
                    ][..],
                    flags,
                ]
                .concat());
                assert!(!output.status.success(), "{body}{flags:?}");
                let stderr = text(&output.stderr);
                // At the local variable's declaration, on the program's
                // third line.
                assert!(
                    stderr.contains(refusal) && stderr.contains("local.c:3:"),
                    "{body}{flags:?}: {stderr}"
                );
                assert!(
                    !stderr.contains("internal error"),
                    "{body}{flags:?}: {stderr}"
                );
            }
            std::fs::remove_file(path).unwrap();
        }
    }

    /// The declaration that names the register may follow a statement
    /// whose operand is the variable: the operand is the register all the
    /// same, and a clobber of it is rejected, as with GCC 13.3. A local
    /// register variable in a register no global variable fixes is
    /// captured by a nested function as without the extension.
    #[test]
    fn a_later_declaration_binds_earlier_operands() {
        let late = temporary("late.c");
        std::fs::write(
            &late,
            "int printf(const char *, ...);
             extern long x;
             __attribute__((noinline)) static void f(void) {
               long out;
               asm volatile(\"movq $11, %0; movq %%r12, %1\" : \"+&r\"(x), \"=r\"(out));
               printf(\"%ld %ld\\n\", x, out);
             }
             register long x asm(\"r12\");
             int main(void) { long saved = x; x = 10; f(); x = saved; return 0; }\n",
        )
        .unwrap();
        let capture = temporary("capture.c");
        std::fs::write(
            &capture,
            "register long x asm(\"r12\");
             int main(void) {
               long saved = x;
               x = 20;
               register long t asm(\"r13\") = 10;
               __attribute__((noinline)) long read_t(void) { return t; }
               __builtin_printf(\"%ld %ld\\n\", x, read_t());
               x = saved;
               return 0;
             }\n",
        )
        .unwrap();
        if linux() {
            for flags in [
                &["-O0"][..],
                &["-O2"],
                &["--backend=native"],
                &["--backend=native", "-O2"],
            ] {
                assert_eq!(
                    built_and_run(&[late.to_str().unwrap()], flags),
                    "11 11\n",
                    "{flags:?}"
                );
                assert_eq!(
                    built_and_run(&[capture.to_str().unwrap()], flags),
                    "20 10\n",
                    "{flags:?}"
                );
            }
        } else {
            eprintln!("skipping the runs: the programs run on x86-64 Linux");
        }
        for operands in ["\"r\"(x)", "\"0\"(x)"] {
            let path = temporary("clobber.c");
            std::fs::write(
                &path,
                format!(
                    "extern long x;
                     static long f(void) {{
                       long out = 0;
                       asm volatile(\"nop\" : \"=r\"(out) : {operands} : \"r12\");
                       return out;
                     }}
                     register long x asm(\"r12\");
                     int main(void) {{ return (int)f(); }}\n"
                ),
            )
            .unwrap();
            let output = bcc(&[
                GCC,
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                path.to_str().unwrap(),
            ]);
            assert!(!output.status.success(), "{operands}");
            assert!(
                text(&output.stderr)
                    .contains("asm-specifier for variable conflicts with asm clobber list"),
                "{operands}: {}",
                text(&output.stderr)
            );
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_file(late).unwrap();
        std::fs::remove_file(capture).unwrap();
    }

    /// What `global_register_asm.c` prints with `-DBORROW`; without it the
    /// program prints the first six lines.
    fn asm_expected(borrow: bool) -> String {
        let all = text(&std::fs::read(fixture("global_register_asm.expected")).unwrap());
        if borrow {
            return all;
        }
        all.lines().take(6).flat_map(|line| [line, "\n"]).collect()
    }

    /// A global register variable that is an `asm` operand is its
    /// register, once or twice in a statement, through LLVM and natively. In
    /// `%rbx` the constraint `b` names the variable's register for other
    /// values, and the variable keeps its value over the statement, as with
    /// GCC.
    #[test]
    fn asm_statements_bind_and_preserve_the_variables() {
        if !linux() {
            eprintln!("skipping: the program runs on x86-64 Linux");
            return;
        }
        let source = fixture("global_register_asm.c");
        for flags in [
            &["-O0"][..],
            &["-O2"],
            &["--backend=llvm", "--opt=bcc", "--llvm-opt=O2"],
            &["--backend=native"],
            &["--backend=native", "--opt=bcc"],
            &["--backend=native", "-O2"],
        ] {
            assert_eq!(
                built_and_run(&[&source], flags),
                asm_expected(false),
                "{flags:?}"
            );
        }
        for flags in [
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"],
            &["--backend=native", "-O2"],
        ] {
            assert_eq!(
                built_and_run(&["-DBORROW", &source], flags),
                asm_expected(true),
                "{flags:?}"
            );
        }
    }

    /// The host GCC prints the expected output of the assembly program at
    /// `-O0` and `-O2`, in `%r12` and in `%rbx`.
    #[test]
    fn the_asm_programs_expected_output_is_gccs() {
        if !linux() {
            return;
        }
        let source = fixture("global_register_asm.c");
        for (flags, borrow) in [
            (&["-O0"][..], false),
            (&["-O2"], false),
            (&["-O0", "-DBORROW"], true),
            (&["-O2", "-DBORROW"], true),
        ] {
            let executable = temporary("asm-reference.exe");
            let built = Command::new("gcc")
                .args(["-std=gnu17", "-w"])
                .args(flags)
                .arg(&source)
                .arg("-o")
                .arg(&executable)
                .output();
            match built {
                | Ok(output) if output.status.success() => {},
                | _ => {
                    eprintln!("skipping: no host GCC builds the fixture");
                    return;
                },
            }
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(text(&run.stdout), asm_expected(borrow), "gcc {flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// Statements GCC 13.3 does not settle: it never finishes compiling a
    /// statement with goto labels that borrows a fixed register, where bcc
    /// keeps the variable as it does without the labels, and its `-O0` and
    /// `-O2` disagree after a clobber of the register, where bcc reads what
    /// the template left there, as `-O0` does. Natively, since `b` names
    /// `%rbx`.
    #[test]
    fn goto_labels_and_clobbers_keep_the_registers_meaning() {
        if !linux() {
            eprintln!("skipping: the program runs on x86-64 Linux");
            return;
        }
        let path = temporary("goto.c");
        std::fs::write(
            &path,
            "int printf(const char *, ...);
             register long x asm(\"rbx\");
             __attribute__((noinline)) static void clobber(void) {
               asm volatile(\"mov $12, %%rbx\" : : : \"rbx\");
             }
             int main(void) {
               long saved = x, out = 0, in = 4;
               x = 10;
               asm goto(\"lea 7(%1), %0; jmp %l[taken]\" : \"=b\"(out) : \"b\"(in) : : taken);
               out = -1;
             taken:
               printf(\"%ld %ld\\n\", x, out);
               asm goto(\"mov $5, %%rbx; jmp %l[next]\" : : : \"rbx\" : next);
             next:
               printf(\"%ld\\n\", x);
               clobber();
               printf(\"%ld\\n\", x);
               x = saved;
               return 0;
             }\n",
        )
        .unwrap();
        for flags in [
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"],
            &["--backend=native", "-O2"],
        ] {
            assert_eq!(
                built_and_run(&[path.to_str().unwrap()], flags),
                "10 11\n5\n12\n",
                "{flags:?}"
            );
        }
        std::fs::remove_file(path).unwrap();
    }

    /// A register variable in `%rsp` reads the stack pointer on every arm,
    /// the interpreter's included: never null and lower in the callee, and
    /// in the interpreter aligned to 16 bytes (compiled code aligns it
    /// only where it calls). The global variable under both identities,
    /// and a local one.
    #[test]
    fn the_stack_pointer_reads_as_a_stack_address() {
        if !linux() {
            eprintln!("skipping: the program runs on x86-64 Linux");
            return;
        }
        let path = temporary("rsp.c");
        std::fs::write(
            &path,
            "register unsigned long long sp asm(\"rsp\");
             __attribute__((noinline)) static unsigned long long inner(int local) {
               register unsigned long long here asm(\"rsp\");
               if (local) return here;
               return sp;
             }
             int main(void) {
               register unsigned long long here asm(\"rsp\");
               unsigned long long outer = sp, callee = inner(0), local = inner(1);
               return (sp == 0) | (here == 0) << 1 | (callee == 0) << 2
                    | (callee >= outer) << 3 | (local >= outer) << 4
             #ifdef ALIGNED
                    | (outer % 16 != 0) << 5 | (callee % 16 != 0) << 6
             #endif
                    ;
             }\n",
        )
        .unwrap();
        let source = path.to_str().unwrap();
        for identity in [GCC, "--compiler-identity=clang"] {
            for flags in [&["--interpret"][..], &["--interpret", "--opt=bcc"]] {
                let output = bcc(&[&[identity, "-DALIGNED", source][..], flags].concat());
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{identity} {flags:?}: {output:?}"
                );
            }
            for flags in [
                &["-O0"][..],
                &["-O2"],
                &["--backend=native"],
                &["--backend=native", "--opt=bcc"],
            ] {
                let executable = temporary("rsp.exe");
                let built = bcc(&[
                    &[identity, source, "-o", executable.to_str().unwrap()][..],
                    flags,
                ]
                .concat());
                assert!(built.status.success(), "{}", text(&built.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(run.status.code(), Some(0), "{identity} {flags:?}");
                std::fs::remove_file(executable).unwrap();
            }
        }
        std::fs::remove_file(path).unwrap();
    }

    /// Builds `inputs` with `flags` under the GCC identity, runs the
    /// executable and returns what it printed.
    fn built_and_run(inputs: &[&str], flags: &[&str]) -> String {
        let executable = temporary("program.exe");
        let built = bcc(&[
            &[GCC, "-o", executable.to_str().unwrap()][..],
            inputs,
            flags,
        ]
        .concat());
        assert!(
            built.status.success(),
            "{inputs:?} {flags:?}: {}",
            text(&built.stderr)
        );
        let run = run_native(&mut Command::new(&executable)).unwrap();
        assert_eq!(run.status.code(), Some(0), "{inputs:?} {flags:?}");
        std::fs::remove_file(executable).unwrap();
        text(&run.stdout)
    }

    fn expected() -> String {
        text(&std::fs::read(fixture("global_register.expected")).unwrap())
    }

    fn fixture(name: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(name)
            .to_str()
            .unwrap()
            .to_owned()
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

    /// Output bytes as text, with Windows line ends made plain.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-global-register-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
