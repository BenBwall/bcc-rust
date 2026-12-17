//! The error limit changes only where the diagnostics stop. For every
//! diagnostics fixture and a corpus of generated malformed inputs, whose
//! diagnostics of every phase, in a header and through macros, the reporter
//! merges in the order of the unit (`docs/design/diagnostic-order.md`), the
//! output at the default limit (Clang's 20 errors) equals the output
//! without a limit when that has at most 19 errors, and otherwise its first
//! 19 errors, with the notes and warnings between them, followed by Clang's
//! `too many errors emitted` fatal error. The phases may stop early
//! (`Context::stop_at_error_limit`), but never so that a diagnostic before
//! the stopping error is lost, changed or added.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own command inputs, temporary files and captured output."
)]

#[cfg(test)]
mod tests {
    use std::{
        fmt::Write as _,
        fs,
        path::{
            Path,
            PathBuf,
        },
        process::Command,
        sync::{
            Mutex,
            atomic::{
                AtomicUsize,
                Ordering,
            },
        },
    };

    /// One compilation: the file, its directory, and its options.
    struct Case {
        file:    String,
        dir:     PathBuf,
        options: Vec<String>,
    }

    /// Lines in the order the reporter writes them, split into diagnostics:
    /// each starts at a line naming its severity and holds its snippet,
    /// notes and help, after any `In file included from` lines before it.
    fn diagnostics(text: &str) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut leading = Vec::new();
        for line in text.lines() {
            let severity = severity(line);
            if let Some(severity) = severity {
                let mut lines = std::mem::take(&mut leading);
                lines.push(line.to_owned());
                out.push((severity.to_owned(), lines));
            } else if line.starts_with("In file included from")
                || line.starts_with("In function")
                || line.starts_with("At top level")
                || out.is_empty()
            {
                leading.push(line.to_owned());
            } else if let Some(last) = out.last_mut() {
                last.1.push(line.to_owned());
            }
        }
        // The summary is compared on its own.
        if let Some(last) = out.last_mut() {
            while last
                .1
                .last()
                .is_some_and(|line| line.is_empty() || line.ends_with(" generated."))
            {
                drop(last.1.pop());
            }
        }
        out
    }

    /// The severity a diagnostic's first line names, in bcc's form
    /// (`error: …`) or Clang's and GCC's (`file:1:2: error: …`).
    fn severity(line: &str) -> Option<&'static str> {
        if line.starts_with(' ') {
            return None;
        }
        for (marker, severity) in [
            ("fatal error", "fatal error"),
            ("error", "error"),
            ("warning", "warning"),
        ] {
            let at_start =
                line.starts_with(&format!("{marker}:")) || line.starts_with(&format!("{marker}["));
            if at_start || line.contains(&format!(": {marker}:")) {
                return Some(severity);
            }
        }
        None
    }

    fn run(case: &Case, limit: bool) -> (Option<i32>, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
        _ = command.arg("-nostdlibinc").args(&case.options);
        if !limit {
            _ = command.arg("-ferror-limit=0");
        }
        let output = command
            .arg(&case.file)
            .current_dir(&case.dir)
            .env("NO_COLOR", "1")
            .env("RUST_BACKTRACE", "0")
            .env_remove("CLICOLOR_FORCE")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }

    /// Whether the limit cut the output, or why the limited output is not
    /// the unlimited one cut at the limit.
    fn check(case: &Case) -> Result<bool, String> {
        let (unlimited_status, unlimited) = run(case, false);
        let (limited_status, limited) = run(case, true);
        if unlimited == limited && unlimited_status == limited_status {
            return Ok(false);
        }
        let all = diagnostics(&unlimited);
        let mut errors = 0;
        let mut kept = Vec::new();
        let mut cut = false;
        for diagnostic in &all {
            if diagnostic.0 == "error" && errors == 19 {
                cut = true;
                break;
            }
            if diagnostic.0 != "warning" {
                errors += 1;
            }
            kept.push(diagnostic.clone());
        }
        if !cut {
            return Err(format!(
                "{}: the output changed without reaching the limit",
                case.file
            ));
        }
        let mut shown = diagnostics(&limited);
        let Some(fatal) = shown.pop() else {
            return Err(format!("{}: no diagnostics", case.file));
        };
        if fatal.0 != "fatal error" || !fatal.1.iter().any(|l| l.contains("too many errors")) {
            return Err(format!("{}: no limit at the end: {:?}", case.file, fatal.1));
        }
        let nonempty = |lines: &[String]| -> Vec<String> {
            lines.iter().filter(|l| !l.is_empty()).cloned().collect()
        };
        if shown.len() != kept.len() {
            return Err(format!(
                "{}: {} diagnostics before the limit, expected {}",
                case.file,
                shown.len(),
                kept.len()
            ));
        }
        for (index, (a, b)) in kept.iter().zip(&shown).enumerate() {
            if nonempty(&a.1) != nonempty(&b.1) {
                return Err(format!(
                    "{}: diagnostic {index} differs:\n{}\nagainst\n{}",
                    case.file,
                    a.1.join("\n"),
                    b.1.join("\n")
                ));
            }
        }
        if limited_status != unlimited_status {
            return Err(format!(
                "{}: status {limited_status:?} against {unlimited_status:?}",
                case.file
            ));
        }
        Ok(true)
    }

    /// Malformed inputs built from fragments that report in every phase,
    /// some folding into one another, deterministically.
    fn generated(directory: &Path) -> Vec<Case> {
        const FRAGMENTS: &[&str] = &[
            "int x{n} = ;",
            "int m{n} = missing{n};",
            "int bad{n}[--];",
            "_Static_assert(0, \"fails {n}\");",
            "_Static_assert }",
            "struct A{n} { unsigned k:0; };",
            "#error e{n}",
            "#warning w{n}",
            "int z{n} = `;",
            "int fn{n}(void) { return nope{n}; }",
            "void g{n}(void) { int a = ; if (a { break; return 3; } }",
            "int h{n}(int x, ) { return x; }",
            "struct T{n} { char; void q; int: -1; };",
            "enum E{n} { x{n}, y{n} =, };",
            "char *p{n} = 7;",
            "void r{n}(void) { goto absent{n}; }",
            "static int unused{n};",
            "void o{n}(void) { int v; int w; }",
            "void f{n}(void) { for ( ; ) { ] } }",
            "#define R{n} 1\n#define R{n} 2",
            "#define P{n}(a, b) a##b\nint pp{n} = P{n}(+, -);",
            "char c{n} = '\\q';",
            "unsigned long long b{n} = 1wb;",
            "#include \"limit-header.h\"",
        ];
        // A header the fragments include, with errors of several phases, read
        // again each time.
        fs::write(
            directory.join("limit-header.h"),
            "int in_header = ;\n#warning in header\nint h = missing_h;\n#error header\n",
        )
        .unwrap();
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % u64::try_from(bound).unwrap()).unwrap()
        };
        let mut cases = Vec::new();
        for index in 0..120 {
            let kinds: Vec<&str> = (0..2 + next(6))
                .map(|_| FRAGMENTS[next(FRAGMENTS.len())])
                .collect();
            let mut source = String::new();
            for line in 0..=next(60) {
                let fragment = kinds[next(kinds.len())];
                writeln!(
                    source,
                    "{}",
                    fragment.replace("{n}", &format!("{index}_{line}"))
                )
                .unwrap();
            }
            let file = format!("input-{index:03}.c");
            fs::write(directory.join(&file), source).unwrap();
            let mut options = vec![
                "--target=x86_64-unknown-linux-gnu".to_owned(),
                "--diagnostic-format=clang".to_owned(),
                "-Wall".to_owned(),
            ];
            if index % 3 == 0 {
                options.push("-Werror".to_owned());
            }
            cases.push(Case {
                file,
                dir: directory.to_owned(),
                options,
            });
        }
        cases
    }

    #[test]
    fn the_limit_only_cuts_the_unlimited_output() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/diagnostics");
        let mut cases: Vec<Case> = fs::read_dir(&fixtures)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "c"))
            .map(|path| Case {
                file:    path.file_name().unwrap().to_string_lossy().into_owned(),
                dir:     fixtures.clone(),
                options: fs::read_to_string(path.with_extension("args"))
                    .unwrap_or_default()
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect(),
            })
            .collect();
        let directory =
            std::env::temp_dir().join(format!("bcc-error-limit-corpus-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        cases.extend(generated(&directory));
        let next = AtomicUsize::new(0);
        let failures = Mutex::new(Vec::new());
        let cut = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                drop(scope.spawn(|| {
                    while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                        match check(case) {
                            | Ok(true) => _ = cut.fetch_add(1, Ordering::Relaxed),
                            | Ok(false) => {},
                            | Err(failure) => failures.lock().unwrap().push(failure),
                        }
                    }
                }));
            }
        });
        for index in 0..120 {
            drop(fs::remove_file(
                directory.join(format!("input-{index:03}.c")),
            ));
        }
        drop(fs::remove_file(directory.join("limit-header.h")));
        drop(fs::remove_dir(&directory));
        let failures = failures.into_inner().unwrap();
        assert!(failures.is_empty(), "{}", failures.join("\n\n"));
        // The corpus reaches the limit often enough to test it.
        let cut = cut.into_inner();
        assert!(cut >= 20, "only {cut} inputs reached the limit");
    }
}
