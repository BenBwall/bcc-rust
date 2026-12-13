//! glibc's `_FORTIFY_SOURCE` checks, which read `__builtin_object_size`
//! (level 2) and `__builtin_dynamic_object_size` (level 3) through the
//! headers' `always_inline` wrappers, under the GCC identity on x86-64
//! Linux: copies within bounds run cleanly on every back end, with and
//! without bcc's optimizer, and each deliberate overflow of
//! `tests/fixtures/programs/fortify_overflows.c`, run in a child process,
//! is stopped by glibc ("buffer overflow detected") exactly when the same
//! program built by GCC 13 and 14 at `-O2` is.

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

    /// What `fortify_overflows.c` prints when GCC builds it at `-O2`, by
    /// fortification level: level 3 also stops cases 4, 9 and 10, whose
    /// allocation's size (from `malloc`, or from a custom allocator's
    /// `alloc_size`) is a runtime value only the dynamic builtin knows.
    const STOPPED: [(&str, &str); 2] = [
        (
            "2",
            "0 abort\n1 abort\n2 abort\n3 abort\n4 ran\n5 abort\n6 ran\n7 abort\n8 abort\n9 \
             ran\n10 ran\n",
        ),
        (
            "3",
            "0 abort\n1 abort\n2 abort\n3 abort\n4 abort\n5 abort\n6 ran\n7 abort\n8 abort\n9 \
             abort\n10 abort\n",
        ),
    ];

    /// Each overflow is stopped where GCC stops it, the closest member
    /// included (case 1, `strcpy` into `r.name`, and case 2 through a
    /// pointer that holds it), and only there (case 6 stays within its
    /// structure, which `memcpy`'s check is about); a custom allocator's
    /// `alloc_size` bounds its object (cases 8 to 10, one byte past it).
    /// GNU extension: GCC manual, "Object Size Checking"; glibc manual,
    /// "Source Fortification".
    #[test]
    fn overflows_are_stopped_where_gcc_stops_them() {
        if !glibc_host() {
            return;
        }
        let source = fixture("fortify_overflows.c");
        for (level, expected) in STOPPED {
            let define = format!("-D_FORTIFY_SOURCE={level}");
            for backend in ["--backend=llvm", "--backend=native"] {
                let executable = temporary("overflows.exe");
                let built = bcc(&[
                    "--compiler-identity=gcc",
                    "--opt=bcc",
                    "-w",
                    backend,
                    &define,
                    &source,
                    "-o",
                    executable.to_str().unwrap(),
                ]);
                assert!(
                    built.status.success(),
                    "{backend} {level}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(
                    (run.status.code(), text(&run.stdout).as_str()),
                    (Some(0), expected),
                    "{backend} _FORTIFY_SOURCE={level}"
                );
                std::fs::remove_file(executable).unwrap();
            }
        }
    }

    /// Copies within bounds pass every check, on every back end, with and
    /// without bcc's optimizer (glibc fortifies only when `__OPTIMIZE__`
    /// is defined), two of them where GCC 13 and 14 stop them: into the
    /// `strndup` copy of an unterminated field, and through a pointer moved
    /// back from a member to its structure. Copies up to the end of a
    /// custom allocator's `alloc_size` object, and from one past it, pass.
    #[test]
    fn copies_within_bounds_run_cleanly() {
        if !glibc_host() {
            return;
        }
        let source = fixture("fortify_in_bounds.c");
        for level in ["2", "3"] {
            let define = format!("-D_FORTIFY_SOURCE={level}");
            for optimizer in ["--opt=none", "--opt=bcc"] {
                let common = [
                    "--compiler-identity=gcc",
                    "-w",
                    optimizer,
                    define.as_str(),
                    source.as_str(),
                ];
                let output = bcc(&[&common[..], &["--interpret"]].concat());
                assert_eq!(
                    (output.status.code(), text(&output.stdout).as_str()),
                    (Some(0), "3640017827\n"),
                    "interpreter {optimizer} {level}: {}",
                    text(&output.stderr)
                );
                for backend in ["--backend=llvm", "--backend=native"] {
                    let executable = temporary("in-bounds.exe");
                    let built = bcc(
                        &[&common[..], &[backend, "-o", executable.to_str().unwrap()]].concat(),
                    );
                    assert!(built.status.success(), "{backend}: {}", text(&built.stderr));
                    let run = run_native(&mut Command::new(&executable)).unwrap();
                    assert_eq!(
                        (run.status.code(), text(&run.stdout).as_str()),
                        (Some(0), "3640017827\n"),
                        "{backend} {optimizer} {level}"
                    );
                    std::fs::remove_file(executable).unwrap();
                }
            }
        }
    }

    /// Whether the host is x86-64 Linux with glibc, whose headers and
    /// library these programs need.
    fn glibc_host() -> bool {
        if cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            true
        } else {
            eprintln!("skipping: fortification needs an x86-64 glibc Linux host");
            false
        }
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
            "bcc-fortify-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
