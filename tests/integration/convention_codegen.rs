//! What code generation does with each calling convention, pinned: every
//! convention in each of its spellings, on each bcc target, under both
//! identities, compiled to bcc's IR from a program that defines, points
//! to, tabulates and calls a function with it. Whether bcc compiles the
//! program or refuses it by name ("not yet supported by lowering: calling
//! conventions") must stay what
//! `tests/fixtures/semantic/convention-codegen.list` records, which was
//! recorded from main before calling conventions became part of function
//! types (`BLESS=1 BCC_CONVENTION_REFERENCE=<bcc>` rewrites it from that
//! binary): a change to analysis must not change what is compiled.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and fixture text."
)]
mod tests {
    use std::{
        fmt::Write as _,
        path::PathBuf,
        process::Command,
        sync::atomic::{
            AtomicUsize,
            Ordering,
        },
    };

    const CONVENTIONS: [(&str, &str); 24] = [
        ("cdecl", "cdecl"),
        ("stdcall", "stdcall"),
        ("fastcall", "fastcall"),
        ("thiscall", "thiscall"),
        ("vectorcall", "vectorcall"),
        ("pascal", "pascal"),
        ("regparm", "regparm(2)"),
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
    ];

    const TARGETS: [&str; 6] = [
        "x86_64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
        "x86_64-w64-windows-gnu",
        "x86_64-pc-windows-msvc",
        "wasm32-unknown-unknown",
        "wasm32-wasip1",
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

    /// Each cell's name and program.
    fn cells() -> Vec<(String, String)> {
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
            if matches!(
                name,
                "cdecl" | "stdcall" | "fastcall" | "thiscall" | "vectorcall"
            ) {
                let keyword = format!("__{name} ");
                spellings.push(("keyword", String::new(), keyword.clone(), keyword));
            }
            for (spelling, l, s, p) in spellings {
                cells.push((format!("{name} {spelling}"), program(&l, &s, &p)));
            }
        }
        cells
    }

    /// What `bcc` does with `source` on `target` under `identity`: its
    /// exit status and whether it refused a convention by name.
    fn verdict(bcc: &std::path::Path, source: &str, target: &str, identity: &str) -> String {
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
                "--emit=ir",
                "-w",
                "t.c",
            ])
            .current_dir(&directory)
            .env("NO_COLOR", "1");
        // The keywords are bcc's with Microsoft's extensions.
        if source.contains("__cdecl ")
            || source.contains("__stdcall ")
            || source.contains("__fastcall ")
            || source.contains("__thiscall ")
            || source.contains("__vectorcall ")
        {
            _ = command.arg("-fms-extensions");
        }
        let output = command.output().unwrap();
        std::fs::remove_dir_all(&directory).unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        let refused = stderr.contains("not yet supported by lowering: calling conventions");
        format!(
            "{} {}",
            output.status.code().unwrap_or(-1),
            if refused { "refused" } else { "compiled" }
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
        for (name, source) in &cells {
            for target in TARGETS {
                for identity in ["clang", "gcc"] {
                    jobs.push((name.as_str(), source.as_str(), target, identity));
                }
            }
        }
        let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        let chunk = jobs.len().div_ceil(threads);
        let lines: Vec<String> = std::thread::scope(|scope| {
            let handles: Vec<_> = jobs
                .chunks(chunk)
                .map(|part| {
                    let bcc = &bcc;
                    scope.spawn(move || {
                        part.iter()
                            .map(|(name, source, target, identity)| {
                                format!(
                                    "{name} {target} {identity} {}",
                                    verdict(bcc, source, target, identity)
                                )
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
            "# CONVENTION SPELLING TARGET IDENTITY STATUS VERDICT, from --emit=ir; recorded from \
             main (tests/integration/convention_codegen.rs).\n",
        );
        for line in &lines {
            writeln!(actual, "{line}").unwrap();
        }
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/semantic/convention-codegen.list");
        if std::env::var_os("BLESS").is_some_and(|value| value == "1") {
            std::fs::write(&path, &actual).unwrap();
            return;
        }
        let recorded = std::fs::read_to_string(&path).unwrap();
        let changed: Vec<String> = recorded
            .lines()
            .zip(actual.lines())
            .filter(|(old, new)| old != new)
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
