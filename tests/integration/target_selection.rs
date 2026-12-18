#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Test processes and captured output use standard owned buffers."
)]

#[cfg(test)]
mod tests {
    use std::{
        io::Write as _,
        process::Command,
    };

    const TRIPLES: [&str; 4] = [
        "x86_64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
        "x86_64-w64-windows-gnu",
        "x86_64-pc-windows-msvc",
    ];

    fn clang() -> std::path::PathBuf {
        let binary = if cfg!(windows) { "clang.exe" } else { "clang" };
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/llvm/bin")
            .join(binary)
    }

    /// Keep Clang reference probes on its resource headers. For musl and
    /// MinGW, Clang searches the C library before them even when
    /// freestanding, and a Linux host has glibc there; the fixture sysroot
    /// stands in for that library on every host.
    const CLANG_LIBRARY_ISOLATION: [&str; 2] =
        ["--sysroot=tests/fixtures/hosted/sysroot", "-nostdlibinc"];

    #[test]
    fn every_target_passes_the_same_clang_and_bcc_c11_probe() {
        let probe = "tests/fixtures/targets/conformance.c";
        for triple in TRIPLES {
            let reference = Command::new(clang())
                .args([
                    &format!("--target={triple}"),
                    "-std=c11",
                    "-ffreestanding",
                    // Only Clang's resource headers: for musl and MinGW,
                    // Clang searches the C library before them even when
                    // freestanding, and a Linux host has glibc there. The
                    // fixture sysroot stands in for that library on every
                    // host, so the probe fails anywhere if it is searched.
                    "--sysroot=tests/fixtures/hosted/sysroot",
                    "-nostdlibinc",
                    "-fsyntax-only",
                    probe,
                ])
                .output()
                .unwrap();
            assert!(
                reference.status.success(),
                "{triple}: {}",
                String::from_utf8_lossy(&reference.stderr)
            );
            let actual = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                // Only the resource headers, as for Clang: compiling for the
                // host, bcc would otherwise read the host's C library.
                .args(["--target", triple, "-std=c11", "-nostdlibinc", probe])
                .output()
                .unwrap();
            let diagnostics = String::from_utf8_lossy(&actual.stderr);
            assert!(
                actual.status.success() && !diagnostics.contains("error:"),
                "{triple}: {diagnostics}"
            );
        }
    }

    #[test]
    fn mingw_calling_conventions_and_declspec_attributes_match_clang() {
        let probe = "tests/fixtures/targets/mingw-callconv.c";
        for standard in ["c17", "gnu17", "c23"] {
            for binary in [clang(), env!("CARGO_BIN_EXE_bcc-rust").into()] {
                let mut command = Command::new(&binary);
                _ = command.args([
                    "--target=x86_64-w64-windows-gnu",
                    &format!("-std={standard}"),
                ]);
                if binary == clang() {
                    _ = command.arg("-fsyntax-only");
                }
                let output = command.arg(probe).output().unwrap();
                let text = String::from_utf8_lossy(&output.stderr);
                assert!(
                    output.status.success() && !text.contains("error:"),
                    "{standard}: {text}"
                );
            }
        }
    }

    #[test]
    fn every_target_passes_the_int128_clang_and_bcc_probe() {
        let probe = "tests/fixtures/targets/int128.c";
        for triple in TRIPLES {
            for binary in [clang(), env!("CARGO_BIN_EXE_bcc-rust").into()] {
                let mut command = Command::new(&binary);
                _ = command.args([&format!("--target={triple}"), "-std=c11"]);
                if binary == clang() {
                    _ = command.arg("-fsyntax-only");
                }
                let output = command.arg(probe).output().unwrap();
                let diagnostics = String::from_utf8_lossy(&output.stderr);
                assert!(
                    output.status.success() && !diagnostics.contains("error:"),
                    "{triple}: {diagnostics}"
                );
            }
        }
    }

    #[test]
    fn every_target_passes_the_atomic_clang_and_bcc_probe() {
        for triple in TRIPLES {
            for standard in ["c11", "c17", "c23"] {
                for binary in [clang(), env!("CARGO_BIN_EXE_bcc-rust").into()] {
                    let mut command = Command::new(&binary);
                    _ = command.args([
                        &format!("--target={triple}"),
                        &format!("-std={standard}"),
                        "-ffreestanding",
                    ]);
                    if binary == clang() {
                        _ = command.args(CLANG_LIBRARY_ISOLATION).arg("-fsyntax-only");
                    }
                    let output = command
                        .arg("tests/fixtures/targets/atomic.c")
                        .output()
                        .unwrap();
                    let diagnostics = String::from_utf8_lossy(&output.stderr);
                    assert!(
                        output.status.success() && !diagnostics.contains("error:"),
                        "{triple} {standard}: {diagnostics}"
                    );
                }
            }
        }
    }

    #[test]
    fn float128_and_type_generic_probe_matches_clang_on_each_target() {
        let probe = "tests/fixtures/targets/float128.c";
        for triple in TRIPLES {
            for standard in ["c11", "c17", "gnu17", "c23"] {
                for binary in [clang(), env!("CARGO_BIN_EXE_bcc-rust").into()] {
                    let mut command = Command::new(&binary);
                    _ = command.args([&format!("--target={triple}"), &format!("-std={standard}")]);
                    if binary == clang() {
                        _ = command.args(CLANG_LIBRARY_ISOLATION).arg("-fsyntax-only");
                    }
                    let output = command.arg(probe).output().unwrap();
                    let diagnostics = String::from_utf8_lossy(&output.stderr);
                    assert!(
                        output.status.success() && !diagnostics.contains("error:"),
                        "{triple} {standard}: {diagnostics}"
                    );
                }
            }
        }
    }

    #[test]
    fn glibc_float128_math_and_stdlib_paths_match_clang() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let sysroot = root.join("target/sysroots/glibc-x86_64-linux");
        if !sysroot.join("usr/include/tgmath.h").exists() {
            eprintln!(
                "skipping: no glibc sysroot at {} (scripts/fetch_libc_sysroots.py fetches it)",
                sysroot.display()
            );
            return;
        }
        let multiarch = sysroot.join("usr/include/x86_64-linux-gnu");
        // Both compilers search the sysroot's directories ahead of their
        // resource directories, so both read glibc's `<tgmath.h>`; with the
        // default search each reads its own (Clang's and bcc's reject
        // `sqrt(1.0q)` alike).
        for standard in ["c17", "gnu17"] {
            for binary in [clang(), env!("CARGO_BIN_EXE_bcc-rust").into()] {
                let output = Command::new(&binary)
                    .args([
                        "--target=x86_64-unknown-linux-gnu",
                        &format!("-std={standard}"),
                        &format!("--sysroot={}", sysroot.display()),
                        "-fsyntax-only",
                        "-isystem",
                    ])
                    .arg(sysroot.join("usr/include"))
                    .arg("-isystem")
                    .arg(&multiarch)
                    .arg("tests/fixtures/targets/glibc-tgmath.c")
                    .output()
                    .unwrap();
                let diagnostics = String::from_utf8_lossy(&output.stderr);
                assert!(
                    output.status.success() && !diagnostics.contains("error:"),
                    "{standard} {}: {diagnostics}",
                    binary.display()
                );
            }
        }
    }

    #[test]
    fn vectors_and_intrinsic_resources_match_clang_on_every_target() {
        for probe in [
            "tests/fixtures/targets/vector.c",
            "tests/fixtures/targets/x86-intrinsics.c",
        ] {
            for triple in TRIPLES {
                for binary in [clang(), env!("CARGO_BIN_EXE_bcc-rust").into()] {
                    let mut command = Command::new(&binary);
                    _ = command.args([&format!("--target={triple}"), "-std=c11", "-ffreestanding"]);
                    if binary == clang() {
                        _ = command.args(CLANG_LIBRARY_ISOLATION).arg("-fsyntax-only");
                    }
                    let output = command.arg(probe).output().unwrap();
                    let diagnostics = String::from_utf8_lossy(&output.stderr);
                    assert!(
                        output.status.success() && !diagnostics.contains("error:"),
                        "{triple}, {probe}: {diagnostics}"
                    );
                }
            }
        }
    }

    #[test]
    fn aliases_and_equals_form_select_the_windows_abi() {
        for triple in [
            "x86_64-w64-windows-gnu",
            "x86_64-w64-mingw32",
            "x86_64-pc-windows-gnu",
        ] {
            let actual = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    &format!("--target={triple}"),
                    "--semantic-types",
                    "--input",
                    "long value;\n",
                ])
                .output()
                .unwrap();
            let diagnostics = String::from_utf8_lossy(&actual.stderr);
            assert!(
                actual.status.success() && !diagnostics.contains("error:"),
                "{diagnostics}"
            );
            assert!(
                diagnostics.contains("target x86_64-w64-windows-gnu"),
                "{diagnostics}"
            );
            assert!(diagnostics.contains("size=4 align=4"), "{diagnostics}");
        }
    }

    /// `<tgmath.h>` is the resource directory's under Clang's identity, as
    /// Clang's own comes ahead of the C library's, and the C library's
    /// under GCC's, as GCC ships none (bcc's then reads the next one).
    #[test]
    fn tgmath_header_follows_each_identity() {
        for (identity, library) in [("clang", "0"), ("gcc", "1")] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    &format!("--compiler-identity={identity}"),
                    "-nostdlibinc",
                    "-idirafter",
                    "tests/fixtures/targets/libc-tgmath",
                    "-E",
                    "-P",
                    "--input",
                    "#include <tgmath.h>\n#ifdef LIBC_TGMATH\nlibrary 1\n#else\nlibrary \
                     0\n#endif\n",
                ])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success(),
                "{identity}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                text.contains(&format!("library {library}")),
                "{identity}: {text}"
            );
        }
    }

    #[test]
    fn unknown_and_missing_target_values_are_cli_errors() {
        for args in [
            vec!["--target", "aarch64-unknown-linux-gnu", "--input", ""],
            vec!["--target"],
        ] {
            let actual = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(args)
                .output()
                .unwrap();
            assert!(!actual.status.success());
            let diagnostics = String::from_utf8_lossy(&actual.stderr);
            assert!(diagnostics.contains("target"), "{diagnostics}");
        }
    }

    #[test]
    fn non_bmp_wide_characters_follow_the_target_encoding() {
        for triple in TRIPLES {
            let source = "int f(void) { return L'\\U0001f600'; }\n";
            let windows = triple.contains("windows");
            let reference = Command::new(clang())
                .args([
                    &format!("--target={triple}"),
                    "-std=c11",
                    "-fsyntax-only",
                    "-x",
                    "c",
                    "-",
                ])
                .stdin(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut reference = reference;
            reference
                .stdin
                .take()
                .unwrap()
                .write_all(source.as_bytes())
                .unwrap();
            assert_eq!(
                reference.wait_with_output().unwrap().status.success(),
                !windows
            );
            let actual = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(["--target", triple, "--input", source])
                .output()
                .unwrap();
            let diagnostics = String::from_utf8_lossy(&actual.stderr);
            assert_eq!(
                diagnostics.contains("error:"),
                windows,
                "{triple}: {diagnostics}"
            );
            if windows {
                assert!(diagnostics.contains("C99 §6.4.4.4p11"), "{diagnostics}");
            }
        }
    }
}
