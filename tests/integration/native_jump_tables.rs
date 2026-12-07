/// Jump tables from the native back end, through the command line: the
/// switches of `src/backend/native/tests/switches.c` print what the
/// interpreter and the LLVM back end print, from the assembled listing and
/// from the direct object, in a position-independent executable, a
/// position-dependent one and a `-fPIC -shared` library, whose tables are
/// read-only data no load-time relocation touches. `-fno-jump-tables`
/// leaves the compare chains, in the WebAssembly back end too.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Test harnesses own process output and file paths outside compilation."
)]
mod tests {
    use std::{
        env,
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

    /// The functions that switch.
    const SWITCHES: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/backend/native/tests/switches.c"
    ));

    /// Their caller.
    const MAIN: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/backend/native/tests/switches_main.c"
    ));

    /// The native pipelines: the listing assembled by the bundled Clang, or
    /// encoded by bcc, after either middle end.
    const ARMS: [&[&str]; 4] = [
        &["--backend=native"],
        &["--backend=native", "--native-object"],
        &["--backend=native", "--opt=bcc"],
        &["--backend=native", "--opt=bcc", "--native-object"],
    ];

    /// Whether this host builds and runs the executables.
    fn runs_here() -> bool {
        if !cfg!(all(
            target_os = "linux",
            target_env = "gnu",
            target_arch = "x86_64"
        )) {
            eprintln!("skipping: the jump-table programs run on an x86-64 glibc Linux host");
            return false;
        }
        if !clang_path().is_file() {
            eprintln!("skipping: no bundled clang");
            return false;
        }
        true
    }

    /// What the interpreter prints for the whole program, which every
    /// executable must print too.
    fn expected(program: &str) -> String {
        let interpreted = bcc(program, &["--interpret"]);
        assert_eq!(
            interpreted.status.code(),
            Some(0),
            "{}",
            text(&interpreted.stderr)
        );
        text(&interpreted.stdout)
    }

    #[test]
    fn switches_through_jump_tables_match_the_interpreter_and_llvm() {
        if !runs_here() {
            return;
        }
        let directory = temporary("programs");
        std::fs::create_dir_all(&directory).unwrap();
        let program = format!("{SWITCHES}{MAIN}");
        let expected = expected(&program);
        let mut builds: Vec<Vec<&str>> = vec![vec![], vec!["--opt=bcc"]];
        for arm in ARMS {
            // A position-independent executable (the default), a
            // position-dependent one, and the compare chains.
            for model in [&[][..], &["-fno-pie", "-no-pie"], &["-fno-jump-tables"]] {
                builds.push([arm, model].concat());
            }
        }
        for (index, flags) in builds.iter().enumerate() {
            let executable = directory.join(format!("switches-{index}"));
            build(&program, flags, &executable);
            let ran = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(
                (ran.status.code(), text(&ran.stdout)),
                (Some(0), expected.clone()),
                "{flags:?}: {}",
                text(&ran.stderr)
            );
        }
        drop(std::fs::remove_dir_all(&directory));
    }

    #[test]
    fn jump_tables_in_a_shared_library_need_no_load_time_relocation() {
        if !runs_here() {
            return;
        }
        let directory = temporary("library");
        std::fs::create_dir_all(&directory).unwrap();
        let expected = expected(&format!("{SWITCHES}{MAIN}"));
        let main = directory.join("main.c");
        std::fs::write(&main, MAIN).unwrap();
        for (index, arm) in ARMS.iter().enumerate() {
            let library = directory.join(format!("libswitches-{index}.so"));
            // LLD refuses a text relocation, and `-z text` says so: a table
            // of addresses in read-only data would not link.
            build(
                SWITCHES,
                &[*arm, &["-fPIC", "-shared", "-Wl,-z,text"]].concat(),
                &library,
            );
            let executable = directory.join(format!("main-{index}"));
            let rpath = format!("-Wl,-rpath,{}", directory.display());
            let built = run_native(
                Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                    .args(*arm)
                    .arg(&main)
                    .arg(&library)
                    .arg(&rpath)
                    .arg("-o")
                    .arg(&executable)
                    .env("NO_COLOR", "1"),
            )
            .unwrap();
            assert!(built.status.success(), "{arm:?}: {}", text(&built.stderr));
            let ran = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(
                (ran.status.code(), text(&ran.stdout)),
                (Some(0), expected.clone()),
                "{arm:?}: {}",
                text(&ran.stderr)
            );
        }
        drop(std::fs::remove_dir_all(&directory));
    }

    /// A function with a `section` attribute has its tables in a section of
    /// their own, so `--gc-sections` drops both when nothing calls it. In
    /// the shared `.rodata`, which the table of `live` keeps, the table of
    /// `dead` kept `dead` and its call of a function no object defines, and
    /// the link failed. A function in `.text` keeps the shared `.rodata`.
    #[test]
    fn an_unused_functions_table_does_not_keep_its_section() {
        const PROGRAM: &str = r#"
extern int unavailable(void);
__attribute__((section(".text.dead"))) int dead(int x) {
    switch (x) {
    case 0: return unavailable();
    case 1: return 5;
    case 2: return 13;
    case 3: return 9;
    default: return 20;
    }
}
__attribute__((section(".text.live"))) int live(int x) {
    switch (x) {
    case 0: return 10;
    case 1: return 12;
    case 2: return 18;
    case 3: return 27;
    default: return 8;
    }
}
int plain(int x) {
    switch (x) {
    case 0: return 3;
    case 1: return 6;
    case 2: return 4;
    case 3: return 1;
    default: return 7;
    }
}
int main(int argc, char **argv) { return live(argc) != 12 || plain(argc) != 6; }
"#;
        let listing = bcc(PROGRAM, &["--backend=native", "--emit=asm"]);
        assert!(listing.status.success(), "{}", text(&listing.stderr));
        let listing = text(&listing.stdout);
        for own in [
            "\t.section\t.rodata.dead,\"a\",@progbits\n\t.p2align\t2\n.LJTI0_0:",
            "\t.section\t.rodata.live,\"a\",@progbits\n\t.p2align\t2\n.LJTI1_0:",
            "\t.section\t.rodata\n\t.p2align\t2\n.LJTI2_0:",
        ] {
            assert!(listing.contains(own), "{own}: {listing}");
        }
        if !runs_here() {
            return;
        }
        let directory = temporary("sections");
        std::fs::create_dir_all(&directory).unwrap();
        for (index, arm) in ARMS.iter().enumerate() {
            let executable = directory.join(format!("sections-{index}"));
            build(
                PROGRAM,
                &[*arm, &["-Wl,--gc-sections"]].concat(),
                &executable,
            );
            let ran = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(ran.status.code(), Some(0), "{arm:?}");
        }
        drop(std::fs::remove_dir_all(&directory));
    }

    /// The option reaches every back end: the native listing loses its
    /// tables and indirect jumps, LLVM's functions get Clang's
    /// `no-jump-tables` attribute, and the WebAssembly text loses its
    /// `br_table`s. The last of the two options wins, as in GCC.
    #[test]
    fn no_jump_tables_is_an_option_of_every_back_end() {
        let listing = |flags: &[&str]| {
            let compiled = bcc(
                SWITCHES,
                &[&["--backend=native", "--emit=asm"], flags].concat(),
            );
            assert!(compiled.status.success(), "{}", text(&compiled.stderr));
            text(&compiled.stdout)
        };
        for target in [
            "x86_64-unknown-linux-gnu",
            "x86_64-w64-windows-gnu",
            "x86_64-pc-windows-msvc",
        ] {
            let target = format!("--target={target}");
            let tables = listing(&[&target]);
            assert!(tables.contains(".LJTI0_0:"), "{tables}");
            assert!(tables.contains("\tjmpq\t*"), "{tables}");
            assert!(
                tables.contains("\t.long\t.LBB0_") && tables.contains("-.LJTI0_0\n"),
                "{tables}"
            );
            let read_only = if target.contains("linux") {
                "\t.section\t.rodata\n\t.p2align\t2\n.LJTI0_0:"
            } else {
                "\t.section\t.rdata,\"dr\"\n\t.p2align\t2\n.LJTI0_0:"
            };
            assert!(tables.contains(read_only), "{tables}");
            for flags in [
                &["-fno-jump-tables"][..],
                &["-fjump-tables", "-fno-jump-tables"],
            ] {
                let chains = listing(&[&[target.as_str()], flags].concat());
                assert!(!chains.contains(".LJTI"), "{chains}");
                assert!(!chains.contains("jmpq\t*"), "{chains}");
            }
            let again = listing(&[&target, "-fno-jump-tables", "-fjump-tables"]);
            assert_eq!(again, tables);
        }
        let llvm = |flags: &[&str]| {
            let compiled = bcc(SWITCHES, &[&["--emit=llvm"], flags].concat());
            assert!(compiled.status.success(), "{}", text(&compiled.stderr));
            text(&compiled.stdout)
        };
        assert!(llvm(&["-fno-jump-tables"]).contains("\"no-jump-tables\"=\"true\""));
        assert!(!llvm(&[]).contains("no-jump-tables"));
        let wat = |flags: &[&str]| {
            let target = ["--target=wasm32-unknown-unknown", "--emit=wat"];
            let compiled = bcc(SWITCHES, &[&target, flags].concat());
            assert!(compiled.status.success(), "{}", text(&compiled.stderr));
            text(&compiled.stdout)
        };
        assert!(wat(&[]).contains("br_table"));
        assert!(wat(&["-fno-jump-tables", "-fjump-tables"]).contains("br_table"));
        assert!(!wat(&["-fno-jump-tables"]).contains("br_table"));
    }

    /// Runs the compiler on the inline `source` with `flags`.
    fn bcc(source: &str, flags: &[&str]) -> Output {
        run_native(
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(flags)
                .args(["--input", source])
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE"),
        )
        .unwrap()
    }

    /// Builds `output` from `source` with bcc and `flags`.
    fn build(source: &str, flags: &[&str], output: &Path) {
        let built = bcc(source, &[flags, &["-o", output.to_str().unwrap()]].concat());
        assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
    }

    fn clang_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/llvm/bin/clang")
    }

    /// Output bytes as text.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        env::temp_dir().join(format!(
            "bcc-native-jump-tables-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
