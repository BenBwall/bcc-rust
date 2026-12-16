//! `-fsplit-stack`: programs whose stack grows in segments on both back
//! ends, LLVM's `"split-stack"` attribute, the personalities' and the
//! linker's part, and the targets, arms and functions refused by name.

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

    /// The fixture's cases each recurse through several times the 64 KiB
    /// of the thread they run in: large frames, stack arguments, structure
    /// results, variable arguments, `alloca` and VLAs, sibling calls,
    /// nested functions, a `longjmp` back across segments, `qsort` calling
    /// back, and the cleanups of `pthread_exit`'s forced unwind. Each kind
    /// counts the calls that started it on a fresh segment, from the
    /// thread's limit at the call and at the entry, and the program fails
    /// unless every kind did at least once (sibling calls are jumps where
    /// the arm makes them). It prints `ok` on every back end and object
    /// writer, with and without
    /// bcc's optimizer, the stack protector and `-fPIC`; without the
    /// option, the first case overflows its thread's stack. Variadic
    /// functions and allocations aligned above 16 bytes are the native back
    /// end's alone (LLVM refuses them, below).
    #[test]
    fn programs_grow_their_stacks_on_both_back_ends() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            eprintln!("skipping: split stacks run on x86-64 GNU/Linux");
            return;
        }
        let source = fixture();
        let common = [
            "--compiler-identity=gcc",
            "-fsplit-stack",
            "-foptimize-sibling-calls",
            "-fexceptions",
            "-DNESTED",
            "-DCLEANUPS",
            source.as_str(),
        ];
        let arms: [&[&str]; 4] = [
            &["--backend=llvm"],
            &["--backend=native", "-DVARIADIC", "-DALIGNED"],
            &[
                "--backend=native",
                "--native-object",
                "-DVARIADIC",
                "-DALIGNED",
            ],
            &[
                "--backend=native",
                "--no-native-object",
                "-DVARIADIC",
                "-DALIGNED",
            ],
        ];
        let variants: [&[&str]; 4] = [
            &["--opt=none"],
            &["--opt=bcc", "-O2"],
            &["--opt=none", "-fstack-protector-all"],
            &["--opt=none", "-fPIC"],
        ];
        for arm in arms {
            for variant in variants {
                let executable = temporary("grown.exe");
                let built = bcc(&[
                    &common[..],
                    arm,
                    variant,
                    &["-o", executable.to_str().unwrap()],
                ]
                .concat());
                assert!(
                    built.status.success(),
                    "{arm:?} {variant:?}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(
                    (run.status.code(), text(&run.stdout).as_str()),
                    (Some(0), "ok\n"),
                    "{arm:?} {variant:?}"
                );
                std::fs::remove_file(executable).unwrap();
            }
        }
        let executable = temporary("overflow.exe");
        let built = bcc(&[
            "--backend=native",
            source.as_str(),
            "-o",
            executable.to_str().unwrap(),
        ]);
        assert!(built.status.success(), "{}", text(&built.stderr));
        let run = run_native(Command::new(&executable).arg("0")).unwrap();
        assert!(!run.status.success(), "{run:?}");
        std::fs::remove_file(executable).unwrap();
    }

    /// LLVM gets Clang's `"split-stack"` attribute on every definition but
    /// one with `no_split_stack`, and refuses by name what LLVM 23 cannot
    /// check: a variadic function, an allocation aligned above 16 bytes,
    /// and (on both back ends) a handler or `no_caller_saved_registers`.
    #[test]
    fn llvm_definitions_get_the_split_stack_attribute() {
        let source = "void use (void *);\nvoid f (void) { char b[300]; use (b); }\n__attribute__ \
                      ((no_split_stack)) void g (void) { char b[300]; use (b); }\n";
        let output = bcc(&[
            "--target=x86_64-unknown-linux-gnu",
            "--compiler-identity=gcc",
            "-fsplit-stack",
            "--emit=llvm",
            "--input",
            source,
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let ir = text(&output.stdout);
        let attributes = |name: &str| {
            let line = ir
                .lines()
                .find(|line| line.starts_with("define") && line.contains(&format!("@{name}(")))
                .unwrap();
            let group = line.rsplit('#').next().unwrap().split(' ').next().unwrap();
            ir.lines()
                .find(|line| line.starts_with(&format!("attributes #{group} ")))
                .unwrap()
                .to_owned()
        };
        assert!(attributes("f").contains("\"split-stack\""), "{ir}");
        assert!(!attributes("g").contains("\"split-stack\""), "{ir}");
        let refused = |source: &str, backend: &str| {
            let output = bcc(&[
                "--target=x86_64-unknown-linux-gnu",
                "--compiler-identity=gcc",
                "-fsplit-stack",
                backend,
                "-S",
                "-o",
                "-",
                "--input",
                source,
            ]);
            assert!(!output.status.success(), "{source}");
            text(&output.stderr)
        };
        let variadic =
            "int v (int n, ...) { char b[300]; __builtin_memset (b, n, 300); return b[n]; }";
        assert!(
            refused(variadic, "--backend=llvm").contains(
                "@v: -fsplit-stack cannot be given to a variadic function, which LLVM 23 cannot \
                 give a stack-limit check with the LLVM back end"
            ),
            "{}",
            refused(variadic, "--backend=llvm")
        );
        let aligned =
            "void use (void *);\nvoid a (int n) { use (__builtin_alloca_with_align (n, 256)); }";
        assert!(
            refused(aligned, "--backend=llvm").contains("a dynamic allocation aligned to 32 bytes"),
            "{}",
            refused(aligned, "--backend=llvm")
        );
        let apply = "void use ();\nvoid ap (void) { __builtin_apply ((void (*) ()) use, \
                     __builtin_apply_args (), 64); }";
        for backend in ["--backend=llvm", "--backend=native"] {
            let message = refused(apply, backend);
            assert!(
                message.contains(
                    "-fsplit-stack cannot be given to a function that calls __builtin_apply"
                ),
                "{backend}: {message}"
            );
        }
        // Through GCC's personality, for `-mgeneral-regs-only`: these
        // functions save no SSE state.
        let directory = temporary("preserved");
        std::fs::create_dir(&directory).unwrap();
        let source = directory.join("preserved.c");
        std::fs::write(
            &source,
            "struct frame;\nvoid use (void *);\n__attribute__ ((no_caller_saved_registers)) void \
             p (void) { char b[300]; use (b); }\n",
        )
        .unwrap();
        let handler = directory.join("handler.c");
        std::fs::write(
            &handler,
            "struct frame;\nvoid use (void *);\n__attribute__ ((interrupt)) void h (struct frame \
             *f) { char b[300]; use (b); }\n",
        )
        .unwrap();
        for backend in ["--backend=llvm", "--backend=native"] {
            let output = bcc(&[
                "--gcc-mode",
                "--target=x86_64-unknown-linux-gnu",
                "-mgeneral-regs-only",
                "-fsplit-stack",
                "-Xbcc",
                backend,
                "-S",
                "-o",
                "-",
                handler.to_str().unwrap(),
            ]);
            assert!(
                text(&output.stderr)
                    .contains("-fsplit-stack cannot be given to an interrupt handler"),
                "{backend}: {}",
                text(&output.stderr)
            );
            let output = bcc(&[
                "--gcc-mode",
                "--target=x86_64-unknown-linux-gnu",
                "-mgeneral-regs-only",
                "-fsplit-stack",
                "-Xbcc",
                backend,
                "-S",
                "-o",
                "-",
                source.to_str().unwrap(),
            ]);
            assert!(!output.status.success(), "{backend}");
            assert!(
                text(&output.stderr).contains(
                    "-fsplit-stack cannot be given to a function with no_caller_saved_registers"
                ),
                "{backend}: {}",
                text(&output.stderr)
            );
        }
        std::fs::remove_dir_all(directory).unwrap();
    }

    /// An `ifunc` resolver gets no stack-limit check on either back end, as
    /// if it had `no_split_stack`, and the unit says it holds such code: a
    /// static executable runs it before the thread pointer is set, where
    /// the check's read of `%fs:0x70` would fault (GCC 13's static build of
    /// the same program does). The LLVM back end refuses a frame of 1 GiB
    /// of stack objects or more, whose check's 32-bit displacement may
    /// wrap.
    #[test]
    fn resolvers_run_unchecked_and_huge_llvm_frames_are_refused() {
        let source = "static int impl (void) { return 42; }\nstatic int (*resolve (void)) (void) \
                      { return impl; }\nint answer (void) __attribute__ ((ifunc \
                      (\"resolve\")));\nint main (void) { return answer () == 42 ? 0 : 1; }\n";
        for backend in ["--backend=native", "--backend=llvm"] {
            let output = bcc(&[
                "--target=x86_64-unknown-linux-gnu",
                "-fsplit-stack",
                backend,
                "-S",
                "-o",
                "-",
                "--input",
                source,
            ]);
            assert!(
                output.status.success(),
                "{backend}: {}",
                text(&output.stderr)
            );
            let listing = text(&output.stdout);
            let resolver = listing
                .split("\nresolve:")
                .nth(1)
                .and_then(|rest| rest.split(".cfi_endproc").next())
                .unwrap_or_else(|| panic!("{backend}: {listing}"));
            assert!(!resolver.contains("__morestack"), "{backend}: {resolver}");
            let main = listing.split("\nmain:").nth(1).unwrap();
            assert!(main.contains("__morestack"), "{backend}: {main}");
            assert!(
                listing.contains(".note.GNU-no-split-stack"),
                "{backend}: {listing}"
            );
            if !cfg!(all(
                target_arch = "x86_64",
                target_os = "linux",
                target_env = "gnu"
            )) {
                continue;
            }
            let executable = temporary("resolver.exe");
            let built = bcc(&[
                "-fsplit-stack",
                "-static",
                backend,
                "--input",
                source,
                "-o",
                executable.to_str().unwrap(),
            ]);
            assert!(built.status.success(), "{backend}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{backend}: {run:?}");
            std::fs::remove_file(executable).unwrap();
        }
        let huge = bcc(&[
            "--target=x86_64-unknown-linux-gnu",
            "-fsplit-stack",
            "--backend=llvm",
            "-S",
            "-o",
            "-",
            "--input",
            "void use (void *);\nvoid f (void) { char b[1u << 30]; use (b); }\n",
        ]);
        assert!(
            text(&huge.stderr).contains(
                "@f: -fsplit-stack cannot be given to a frame with 1073741824 bytes of stack \
                 objects, 1 GiB or more"
            ),
            "{}",
            text(&huge.stderr)
        );
    }

    /// Only `x86_64-unknown-linux-gnu` has split stacks: the option is
    /// refused by name for the other targets, and with `-fcf-protection` on
    /// the LLVM back end, wherever machine code is written. `--emit=ir`
    /// and the interpreter, whose frames are not on a machine stack, take
    /// it on any target.
    #[test]
    fn split_stacks_are_refused_where_the_code_would_not_grow() {
        let source = "int main (void) { return 0; }";
        for target in [
            "x86_64-unknown-linux-musl",
            "x86_64-w64-windows-gnu",
            "x86_64-pc-windows-msvc",
            "wasm32-unknown-unknown",
        ] {
            let output = bcc(&[
                &format!("--target={target}"),
                "-fsplit-stack",
                "-S",
                "-o",
                "-",
                "--input",
                source,
            ]);
            assert_eq!(output.status.code(), Some(1), "{target}");
            assert!(
                text(&output.stderr).contains(&format!(
                    "'-fsplit-stack' is not supported for target '{target}'"
                )),
                "{target}: {}",
                text(&output.stderr)
            );
            let ir = bcc(&[
                &format!("--target={target}"),
                "-fsplit-stack",
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(ir.status.success(), "{target}: {}", text(&ir.stderr));
        }
        let later = bcc(&[
            "--target=x86_64-pc-windows-msvc",
            "-fsplit-stack",
            "-fno-split-stack",
            "-S",
            "-o",
            "-",
            "--input",
            source,
        ]);
        assert!(later.status.success(), "{}", text(&later.stderr));
        let protected = bcc(&[
            "--target=x86_64-unknown-linux-gnu",
            "-fsplit-stack",
            "-fcf-protection",
            "-S",
            "-o",
            "-",
            "--input",
            source,
        ]);
        assert_eq!(protected.status.code(), Some(1));
        assert!(
            text(&protected.stderr).contains(
                "'-fcf-protection' cannot be combined with '-fsplit-stack' with the LLVM back end"
            ),
            "{}",
            text(&protected.stderr)
        );
        if cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            let interpreted = bcc(&["-fsplit-stack", "--interpret", "--input", source]);
            assert_eq!(
                interpreted.status.code(),
                Some(0),
                "{}",
                text(&interpreted.stderr)
            );
        }
    }

    /// The GCC and Clang personalities pass the option to bcc, which checks
    /// each function's stack and passes it to its link, where the bundled
    /// clang adds `--wrap=pthread_create` so that libgcc sets each new
    /// thread's limit (`command_lines_follow_the_options` pins that link
    /// line). Without it a thread never grows its stack, and the fixture's
    /// first case overflows its 64 KiB: that half runs on an x86-64
    /// GNU/Linux host only.
    #[test]
    fn personalities_pass_the_option_to_the_compiler_and_the_link() {
        let directory = temporary("personality");
        std::fs::create_dir(&directory).unwrap();
        let source = directory.join("one.c");
        std::fs::write(
            &source,
            "int one (int x) { return x + 1; }\nint main (void) { return one (0); }\n",
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let executable = directory.join("one.exe");
        for personality in ["--gcc-mode", "--clang-mode"] {
            let output = bcc(&[
                personality,
                "--target=x86_64-unknown-linux-gnu",
                "-fsplit-stack",
                "-S",
                "-o",
                "-",
                source,
            ]);
            assert!(
                output.status.success(),
                "{personality}: {}",
                text(&output.stderr)
            );
            assert!(
                text(&output.stdout).contains("\tcallq\t__morestack\n"),
                "{personality}: {}",
                text(&output.stdout)
            );
            // The driver's dry run shows the compilation it would run,
            // which links the executable too.
            let dry = bcc(&[
                personality,
                "--target=x86_64-unknown-linux-gnu",
                "-fsplit-stack",
                "-###",
                source,
                "-o",
                executable.to_str().unwrap(),
            ]);
            assert!(dry.status.success(), "{personality}: {}", text(&dry.stderr));
            let commands = format!("{}{}", text(&dry.stdout), text(&dry.stderr));
            let compilation = commands
                .lines()
                .find(|line| line.contains("--driver-name="))
                .unwrap_or_else(|| panic!("{personality}: {commands}"));
            assert!(
                compilation.contains("-fsplit-stack") && compilation.contains("--output="),
                "{personality}: {compilation}"
            );
            if !cfg!(all(
                target_arch = "x86_64",
                target_os = "linux",
                target_env = "gnu"
            )) {
                continue;
            }
            let fixture = fixture();
            let built = bcc(&[
                personality,
                "-fsplit-stack",
                "-pthread",
                fixture.as_str(),
                "-o",
                executable.to_str().unwrap(),
            ]);
            assert!(
                built.status.success(),
                "{personality}: {}",
                text(&built.stderr)
            );
            let run = run_native(Command::new(&executable).arg("0")).unwrap();
            assert_eq!(
                (run.status.code(), text(&run.stdout).as_str()),
                (Some(0), "ok\n"),
                "{personality}"
            );
        }
        std::fs::remove_dir_all(directory).unwrap();
    }

    fn fixture() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/split_stack_growth.c")
            .to_str()
            .unwrap()
            .to_owned()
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
            "bcc-split-stack-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
