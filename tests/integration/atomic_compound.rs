//! Compound assignment, increment and decrement of `_Atomic` arithmetic and
//! pointer objects on every back end (C11 §6.5.16.2p3).
//! `tests/fixtures/programs/atomic_compound.c` (floating objects) and
//! `atomic_half.c` (16-bit floating objects, built for each half type) print
//! what the compiler each identity claims prints, built by the bundled Clang
//! or the host GCC: the two keep a half's excess `float` precision in
//! different places. `atomic_compound_integers.c` (integer and pointer
//! objects) prints what GCC prints under every identity, because the bundled
//! Clang miscompiles it, and also built for `wasm32-wasip1`, whose ILP32
//! data model it avoids depending on. `atomic_complex.c` (complex objects)
//! prints what GCC, and the bundled Clang, print under every identity.
//! `atomic_member_abi.c` links halves passing records with atomic members
//! between bcc and the claimed compiler.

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

    const CLANG: &str = "target/llvm/bin/clang";
    const IDENTITIES: [(&str, &str); 2] = [
        ("--compiler-identity=clang", CLANG),
        ("--compiler-identity=gcc", "gcc"),
    ];

    /// `float`, `double`, x87 `long double` and `__float128` objects with
    /// operands of each floating and integer type, every operator, and the
    /// result's value and type.
    #[test]
    fn floating_objects_match_the_claimed_compiler() {
        for (identity, compiler) in IDENTITIES {
            if let Some(expected) = reference(compiler, "atomic_compound.c", &[]) {
                matches_on_every_back_end(identity, "atomic_compound.c", &[], &expected);
            }
        }
    }

    /// Integer objects with floating and other integer operands, `_Bool`,
    /// and pointer `+=` and `-=`, which the bundled Clang rejects.
    #[test]
    fn integer_objects_match_gcc_under_every_identity() {
        let Some(expected) = reference("gcc", "atomic_compound_integers.c", &[]) else {
            return;
        };
        for (identity, _) in IDENTITIES {
            matches_on_every_back_end(identity, "atomic_compound_integers.c", &[], &expected);
            matches_on_wasm(identity, "atomic_compound_integers.c", &[], &expected);
        }
    }

    /// `float`, `double` and x87 `long double` complex objects, and GNU
    /// complex integer objects: initialization, assignment, compound
    /// assignment, `++` and `--`, and the `<stdatomic.h>` operations. For
    /// `wasm32-wasip1` the fixture leaves out the 32-byte `long double`
    /// objects, which that back end refuses to compare-exchange, and
    /// complex multiplication and division, whose routines (`__mulsc3`)
    /// its C library lacks. On the MSVC target `long double` is `double`,
    /// so its objects are 16 bytes; the interpreter runs that data model.
    #[test]
    fn complex_objects_match_gcc_under_every_identity() {
        let Some(expected) = reference("gcc", "atomic_complex.c", &[]) else {
            return;
        };
        let wasm = ["-DNO_COMPLEX_MULTIPLY", "-DNO_32_BYTE_ATOMICS"];
        let wasm_expected = reference("gcc", "atomic_complex.c", &wasm).unwrap();
        for (identity, _) in IDENTITIES {
            matches_on_every_back_end(identity, "atomic_complex.c", &[], &expected);
            matches_on_wasm(identity, "atomic_complex.c", &wasm, &wasm_expected);
            let output = bcc(&[
                identity,
                "--target=x86_64-pc-windows-msvc",
                "-nostdlibinc",
                "-DDECLARE_PRINTF",
                "--interpret",
                &fixture("atomic_complex.c"),
            ]);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{identity} MSVC: {}",
                text(&output.stderr)
            );
            assert_eq!(
                text(&output.stdout),
                expected.replace("long double: size 32", "long double: size 16"),
                "{identity} MSVC"
            );
        }
    }

    /// `_Atomic` and plain members of a packed structure, below the
    /// alignment of their size, which every back end reads, writes and
    /// updates through libatomic's generic routines, as Clang does: the
    /// read-modify-write builtins (`fetch_add` and the rest, `__atomic`,
    /// `__sync` and `<stdatomic.h>`) by a compare-exchange loop over them,
    /// which the native back end used to refuse. GCC 13 and 14 crash on
    /// the `double _Complex` member, so the bundled Clang is the reference.
    #[test]
    fn under_aligned_objects_match_clang_under_every_identity() {
        let Some(expected) = reference(CLANG, "atomic_packed.c", &[]) else {
            return;
        };
        for (identity, _) in IDENTITIES {
            matches_on_every_back_end(identity, "atomic_packed.c", &[], &expected);
        }
    }

    /// The fixture built for `wasm32-wasip1`, unoptimized and with both
    /// optimizers, prints `expected` under Node's WASI; without `node` on
    /// the path this is skipped.
    fn matches_on_wasm(identity: &str, name: &str, defines: &[&str], expected: &str) {
        if !Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping wasm32: node is not on the path");
            return;
        }
        let source = fixture(name);
        let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/wasm/run.mjs");
        for flags in [&["-O0"][..], &["-O2"], &["--opt=bcc"]] {
            let module = temporary("atomic.wasm");
            let built = bcc(&[
                &[
                    identity,
                    "--target=wasm32-wasip1",
                    &source,
                    "-o",
                    module.to_str().unwrap(),
                ][..],
                defines,
                flags,
            ]
            .concat());
            assert!(
                built.status.success(),
                "{identity} wasm32 {flags:?}: {}",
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
                "{identity} wasm32 {flags:?}: {}",
                text(&run.stderr)
            );
            assert_eq!(text(&run.stdout), expected, "{identity} wasm32 {flags:?}");
            std::fs::remove_file(module).unwrap();
        }
    }

    /// `_Atomic _Float16`, `__bf16` and Clang's `__fp16` objects with each
    /// identity's excess precision, and integer objects with half operands.
    #[test]
    fn half_objects_match_the_claimed_compiler() {
        for half in ["-DHALF=_Float16", "-DHALF=__bf16", "-DHALF=__fp16"] {
            for (identity, compiler) in IDENTITIES {
                // GCC provides no `__fp16` on x86-64.
                if half == "-DHALF=__fp16" && compiler == "gcc" {
                    continue;
                }
                if let Some(expected) = reference(compiler, "atomic_half.c", &[half]) {
                    matches_on_every_back_end(identity, "atomic_half.c", &[half], &expected);
                }
            }
        }
    }

    /// `atomic_member_abi.c`: records with atomic members and atomic
    /// complex values cross between halves built by bcc's back ends and by
    /// the compiler each identity claims, which pass them differently
    /// (Clang in memory, GCC in registers), in every pairing.
    #[test]
    fn atomic_member_records_link_with_the_claimed_compiler() {
        let name = "atomic_member_abi.c";
        for (identity, compiler) in IDENTITIES {
            let Some(expected) = reference(compiler, name, &[]) else {
                continue;
            };
            let source = fixture(name);
            let bcc_binary = env!("CARGO_BIN_EXE_bcc-rust");
            let compilers: [&[&str]; 4] = [
                &[compiler, "-O0", "-w"],
                &[bcc_binary, identity, "-O0"],
                &[bcc_binary, identity, "--backend=native", "--opt=bcc"],
                &[bcc_binary, identity, "--backend=native", "--native-object"],
            ];
            let half = |compiler: &[&str], which: &str| {
                let object = temporary(&format!("{which}.o"));
                let built = Command::new(compiler[0])
                    .args(&compiler[1..])
                    .args([&source, which, "-c", "-o", object.to_str().unwrap()])
                    .output()
                    .unwrap();
                assert!(
                    built.status.success(),
                    "{compiler:?}: {}",
                    text(&built.stderr)
                );
                object
            };
            for callee in compilers {
                let definitions = half(callee, "-DCALLEE_ONLY");
                for caller in compilers {
                    let checks = half(caller, "-DCALLER_ONLY");
                    let executable = temporary("abi.exe");
                    let linked = Command::new(compiler)
                        .args([&definitions, &checks])
                        .arg("-o")
                        .arg(&executable)
                        .arg("-latomic")
                        .output()
                        .unwrap();
                    assert!(linked.status.success(), "{}", text(&linked.stderr));
                    let run = run_native(&mut Command::new(&executable)).unwrap();
                    assert_eq!(text(&run.stdout), expected, "{callee:?} {caller:?}");
                    std::fs::remove_file(executable).unwrap();
                    std::fs::remove_file(checks).unwrap();
                }
                std::fs::remove_file(definitions).unwrap();
            }
        }
    }

    fn matches_on_every_back_end(identity: &str, name: &str, defines: &[&str], expected: &str) {
        let source = fixture(name);
        for flags in [
            &["--interpret", "--opt=none"][..],
            &["--interpret", "--opt=bcc"],
        ] {
            let output = bcc(&[&[identity, &source][..], defines, flags].concat());
            assert_eq!(
                output.status.code(),
                Some(0),
                "{identity} {defines:?} {flags:?}: {}",
                text(&output.stderr)
            );
            assert_eq!(
                text(&output.stdout),
                expected,
                "{identity} {defines:?} {flags:?}"
            );
        }
        for flags in [
            &["-O0"][..],
            &["-O2"],
            &["--backend=native"],
            &["--backend=native", "--opt=bcc"],
            // A library makes the driver link the object in a later step,
            // which must add libatomic as the one-step link does.
            &["--backend=native", "-lm"],
            &["-O0", "-lm"],
        ] {
            let executable = temporary("atomic.exe");
            let built = bcc(&[
                &[identity, &source, "-o", executable.to_str().unwrap()][..],
                defines,
                flags,
            ]
            .concat());
            assert!(
                built.status.success(),
                "{identity} {defines:?} {flags:?}: {}",
                text(&built.stderr)
            );
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(
                run.status.code(),
                Some(0),
                "{identity} {defines:?} {flags:?}"
            );
            assert_eq!(
                text(&run.stdout),
                expected,
                "{identity} {defines:?} {flags:?}"
            );
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// The output of fixture `name` built by `compiler` without contraction,
    /// which bcc does not perform, or `None` (skipping) off x86-64 Linux or
    /// when the host GCC cannot build it (GCC 13 and later provide `__bf16`).
    fn reference(compiler: &str, name: &str, defines: &[&str]) -> Option<String> {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return None;
        }
        let executable = temporary("reference.exe");
        let built = Command::new(compiler)
            .args(defines)
            .arg(fixture(name))
            .args(["-std=gnu17", "-O0", "-ffp-contract=off", "-w", "-o"])
            .arg(&executable)
            .arg("-latomic")
            .output();
        match built {
            | Ok(output) if output.status.success() => {},
            | _ if compiler == "gcc" => {
                eprintln!("skipping the GCC reference: no host GCC builds {name} {defines:?}");
                return None;
            },
            | built => panic!("{compiler} {name}: {built:?}"),
        }
        let run = run_native(&mut Command::new(&executable)).unwrap();
        assert_eq!(run.status.code(), Some(0), "{compiler} {name}");
        std::fs::remove_file(executable).unwrap();
        Some(text(&run.stdout))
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
            "bcc-atomic-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
