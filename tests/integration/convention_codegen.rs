//! What code generation does with each calling convention, pinned: every
//! convention in each of its spellings (the Microsoft keywords among them),
//! `regparm` at several counts and `no_caller_saved_registers`, on each bcc
//! target, under both identities, in two programs (one that defines, points
//! to, tabulates and calls a function with it, and one with the placements
//! the compilers part on: after a `*`, on a function returning a pointer),
//! compiled to bcc's IR, to LLVM's assembly and to the native back end's.
//! Whether bcc compiles each cell, refuses it by name ("not yet supported
//! by lowering: calling conventions") or stops at another error must stay what
//! `tests/fixtures/semantic/convention-codegen.list` records, which was
//! recorded from main before calling conventions became part of function
//! types (`BLESS=1 BCC_CONVENTION_REFERENCE=<bcc>` rewrites it from that
//! binary): a change to analysis must not change what is compiled, but for
//! the cells `convention-codegen.changes` lists, each from main's verdict
//! to the one this branch gives on purpose (`BLESS_CHANGES=1` rewrites it).
//! Each cell bcc compiles must also compile to exactly the program without the
//! convention, byte for byte, but for `no_caller_saved_registers`, which bcc
//! implements.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and fixture text."
)]
mod tests {
    use std::{
        collections::HashMap,
        fmt::Write as _,
        path::{
            Path,
            PathBuf,
        },
        process::Command,
        sync::atomic::{
            AtomicUsize,
            Ordering,
        },
    };

    /// Each convention's name in the list and how an attribute writes it.
    const CONVENTIONS: [(&str, &str); 29] = [
        ("cdecl", "cdecl"),
        ("stdcall", "stdcall"),
        ("fastcall", "fastcall"),
        ("thiscall", "thiscall"),
        ("vectorcall", "vectorcall"),
        ("pascal", "pascal"),
        ("regparm", "regparm(2)"),
        ("regparm0", "regparm(0)"),
        ("regparm1", "regparm(1)"),
        ("regparm3", "regparm(3)"),
        ("regparm6", "regparm(6)"),
        ("ms_abi", "ms_abi"),
        ("sysv_abi", "sysv_abi"),
        ("regcall", "regcall"),
        ("preserve_most", "preserve_most"),
        ("preserve_all", "preserve_all"),
        ("preserve_none", "preserve_none"),
        ("swiftcall", "swiftcall"),
        ("swiftasynccall", "swiftasynccall"),
        ("intel_ocl_bicc", "intel_ocl_bicc"),
        ("pcs", "pcs(\"aapcs\")"),
        ("aarch64_vector_pcs", "aarch64_vector_pcs"),
        ("aarch64_sve_pcs", "aarch64_sve_pcs"),
        ("riscv_vector_cc", "riscv_vector_cc"),
        ("riscv_vls_cc", "riscv_vls_cc"),
        ("m68k_rtd", "m68k_rtd"),
        ("device_kernel", "device_kernel"),
        ("no_callee_saved_registers", "no_callee_saved_registers"),
        ("no_caller_saved_registers", "no_caller_saved_registers"),
    ];

    /// The conventions Clang also takes as a Microsoft keyword.
    const KEYWORDS: [&str; 7] = [
        "cdecl",
        "stdcall",
        "fastcall",
        "thiscall",
        "vectorcall",
        "pascal",
        "regcall",
    ];

    const TARGETS: [&str; 6] = [
        "x86_64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
        "x86_64-w64-windows-gnu",
        "x86_64-pc-windows-msvc",
        "wasm32-unknown-unknown",
        "wasm32-wasip1",
    ];

    /// Each way of compiling a cell: its name in the list and bcc's options.
    const MODES: [(&str, &[&str]); 3] = [
        ("ir", &["--emit=ir"]),
        ("llvm-asm", &["-S", "-O1", "-o", "-"]),
        ("native-asm", &["--backend=native", "-S", "-o", "-"]),
    ];

    /// The program for a convention written before the declaration (`l`),
    /// among the specifiers (`s`) and in a pointer declarator (`p`): valid
    /// C for each compiler wherever it takes the convention, the table's
    /// pointers taking it from the typedef name, and `fq` one pointer deep,
    /// where both compilers apply a convention written before it.
    fn program(l: &str, s: &str, p: &str) -> String {
        format!(
            "{l}typedef int {s}ft(int, double);\n{l}int {s}f(int a, double b);\n{l}int {s}f(int \
             a, double b) {{ return a + (int)b; }}\nft *fp = f;\nft *tab[2] = {{ f, f }};\n{l}int \
             ({p}*fq)(int, double) = f;\nint g(void) {{ return f(1, 2.0) + fp(3, 4.0) + tab[1](5, \
             6.0) + fq(7, 8.0); }}\n"
        )
    }

    /// The placements the compilers part on: a convention after a `*` (the
    /// pointed-to function's in both), and among the specifiers of a
    /// function that returns a pointer to one (the declared function's).
    fn placement(l: &str, s: &str, after_star: &str) -> String {
        format!(
            "{l}int {s}h(int a, double b) {{ return a - (int)b; }}\n__typeof__(h) *hp = h;\nint \
             (*{after_star}hq)(int, double);\nstatic int k(int a, double b) {{ return a * (int)b; \
             }}\n{l}int {s}(*pick(int which))(int, double) {{ (void)which; return k; }}\nint \
             g2(void) {{ return h(1, 2.0) + hp(3, 4.0) + pick(0)(5, 6.0) + (hq ? hq(7, 8.0) : 0); \
             }}\n"
        )
    }

    /// Each cell's name and its program, with the program written without
    /// the convention.
    fn cells() -> Vec<(String, String, String)> {
        let mut cells = Vec::new();
        for (name, written) in CONVENTIONS {
            let gnu = format!("__attribute__(({written})) ");
            let mut spellings = vec![
                ("gnu", String::new(), gnu.clone(), gnu),
                (
                    "gnu-scope",
                    format!("[[gnu::{written}]] "),
                    String::new(),
                    String::new(),
                ),
                (
                    "clang-scope",
                    format!("[[clang::{written}]] "),
                    String::new(),
                    String::new(),
                ),
            ];
            if KEYWORDS.contains(&name) {
                let keyword = format!("__{name} ");
                spellings.push(("keyword", String::new(), keyword.clone(), keyword));
            }
            for (spelling, l, s, p) in spellings {
                cells.push((
                    format!("{name} {spelling} program"),
                    program(&l, &s, &p),
                    program("", "", ""),
                ));
                // After a `*` only the GNU spelling and the keyword stand
                // for the pointer's function.
                cells.push((
                    format!("{name} {spelling} placement"),
                    placement(&l, &s, &p),
                    placement("", "", ""),
                ));
            }
        }
        cells
    }

    /// What `bcc` does with `source` on `target` under `identity` in
    /// `mode`: its exit status, whether it refused a convention by name,
    /// and its output.
    fn compile(
        bcc: &Path,
        source: &str,
        target: &str,
        identity: &str,
        mode: &[&str],
    ) -> (i32, bool, Vec<u8>) {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "bcc-convention-codegen-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("t.c"), source).unwrap();
        let mut command = Command::new(bcc);
        _ = command
            .args([
                &format!("--target={target}"),
                &format!("--compiler-identity={identity}"),
                "-w",
            ])
            .args(mode)
            .arg("t.c")
            .current_dir(&directory)
            .env("NO_COLOR", "1");
        // The keywords are bcc's with Microsoft's extensions.
        if KEYWORDS
            .iter()
            .any(|keyword| source.contains(&format!("__{keyword} ")))
        {
            _ = command.arg("-fms-extensions");
        }
        let output = command.output().unwrap();
        std::fs::remove_dir_all(&directory).unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        (
            output.status.code().unwrap_or(-1),
            stderr.contains("not yet supported by lowering: calling conventions"),
            output.stdout,
        )
    }

    #[test]
    fn conventions_compile_or_are_refused_as_before() {
        let reference = std::env::var_os("BCC_CONVENTION_REFERENCE");
        let bcc = reference.as_ref().map_or_else(
            || PathBuf::from(env!("CARGO_BIN_EXE_bcc-rust")),
            PathBuf::from,
        );
        let cells = cells();
        let mut jobs = Vec::new();
        for (name, source, plain) in &cells {
            for target in TARGETS {
                for identity in ["clang", "gcc"] {
                    for (mode, options) in MODES {
                        jobs.push((
                            name.as_str(),
                            source.as_str(),
                            plain.as_str(),
                            target,
                            identity,
                            mode,
                            options,
                        ));
                    }
                }
            }
        }
        let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        let chunk = jobs.len().div_ceil(threads);
        let results: Vec<(String, Option<String>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = jobs
                .chunks(chunk)
                .map(|part| {
                    let bcc = &bcc;
                    scope.spawn(move || {
                        // The plain program's output, once per target,
                        // identity, mode and program.
                        let mut plain_outputs = HashMap::new();
                        part.iter()
                            .map(|&(name, source, plain, target, identity, mode, options)| {
                                let (status, refused, output) =
                                    compile(bcc, source, target, identity, options);
                                let verdict = if refused {
                                    "refused"
                                } else if status == 0 {
                                    "compiled"
                                } else {
                                    "error"
                                };
                                let line =
                                    format!("{name} {target} {identity} {mode} {status} {verdict}");
                                // `no_caller_saved_registers` is no convention:
                                // bcc implements it, saving every register it
                                // uses.
                                let differs = (status == 0
                                    && !refused
                                    && !name.starts_with("no_caller_saved_registers"))
                                .then(|| {
                                    let expected = plain_outputs
                                        .entry((plain, target, identity, mode))
                                        .or_insert_with(|| {
                                            compile(bcc, plain, target, identity, options).2
                                        });
                                    (*expected != output).then(|| line.clone())
                                })
                                .flatten();
                                (line, differs)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap())
                .collect()
        });
        let mut actual = String::from(
            "# CONVENTION SPELLING PROGRAM TARGET IDENTITY MODE STATUS VERDICT; recorded from \
             main (tests/integration/convention_codegen.rs).\n",
        );
        for (line, _) in &results {
            writeln!(actual, "{line}").unwrap();
        }
        let differing: Vec<&String> = results
            .iter()
            .filter_map(|(_, differs)| differs.as_ref())
            .collect();
        assert!(
            differing.is_empty(),
            "{} compiled cells differ from the program without the convention:\n{}",
            differing.len(),
            differing
                .iter()
                .map(|line| line.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        );
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/semantic/convention-codegen.list");
        if std::env::var_os("BLESS").is_some_and(|value| value == "1") {
            std::fs::write(&path, &actual).unwrap();
            return;
        }
        let recorded = std::fs::read_to_string(&path).unwrap();
        // The changes made on purpose, each from main's verdict to this one:
        // the `__pascal` and `__regcall` keywords main did not have, the
        // keywords Clang does not apply on WebAssembly, and Clang's
        // `device_kernel` on a function's returned pointer.
        let changes_path = path.with_extension("changes");
        if std::env::var_os("BLESS_CHANGES").is_some_and(|value| value == "1") {
            let mut listed = String::from(
                "# MAIN-VERDICT => VERDICT, the cells that compile otherwise than main on purpose \
                 (tests/integration/convention_codegen.rs).\n",
            );
            for (old, new) in recorded
                .lines()
                .zip(actual.lines())
                .filter(|(old, new)| old != new)
            {
                writeln!(listed, "{old} => {new}").unwrap();
            }
            std::fs::write(&changes_path, listed).unwrap();
            return;
        }
        let listed = std::fs::read_to_string(&changes_path).unwrap();
        let deliberate: Vec<(&str, &str)> = listed
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once(" => "))
            .collect();
        let changed: Vec<String> = recorded
            .lines()
            .zip(actual.lines())
            .filter(|&(old, new)| old != new && !deliberate.contains(&(old, new)))
            .map(|(old, new)| format!("main: {old}\n bcc: {new}"))
            .collect();
        assert!(
            changed.is_empty() && recorded.lines().count() == actual.lines().count(),
            "{} cells compile otherwise than main:\n{}",
            changed.len(),
            changed.join("\n")
        );
    }
}
