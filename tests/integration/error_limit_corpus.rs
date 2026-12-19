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

    /// Inputs whose stopping error falls in each phase in turn, after
    /// errors of the other phases, often inside a construct still open
    /// where the preprocessor's errors reach the limit: a function or an
    /// initializer with an undeclared name read before `#error` lines, then
    /// closed after them. The early stops must leave what is shown alone.
    fn generated_across_phases(directory: &Path) -> Vec<Case> {
        // Errors of each phase, at file scope and inside a function.
        const FILE_SCOPE: [&[&str]; 3] = [
            &[
                "#error e{n}",
                "#define R{n} 1\n#define R{n} 2\n#if 1 +\n#endif",
            ],
            &["int p{n} = ;", "int q{n}[] = { 1, };\nint r{n} = (;"],
            &["int s{n} = missing{n};", "char *t{n} = 7;"],
        ];
        const IN_FUNCTION: [&[&str]; 3] = [
            &["#error e{n}", "#warning w{n}"],
            &["  v = ;", "  if (v { }"],
            &["  (void)missing{n};", "  missing{n}();"],
        ];
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % u64::try_from(bound).unwrap()).unwrap()
        };
        let mut cases = Vec::new();
        for index in 0..360 {
            let stopping = index % 3;
            let mut lines = Vec::new();
            let mut item = 0;
            let mut fragment = |table: &[&str], choice: usize, lines: &mut Vec<String>| {
                lines.push(table[choice % table.len()].replace("{n}", &format!("{index}_{item}")));
                item += 1;
            };
            // Earlier errors of the other phases.
            for _ in 0..next(6) {
                let phase = (stopping + 1 + next(2)) % 3;
                fragment(FILE_SCOPE[phase], next(2), &mut lines);
            }
            // The stopping phase's errors, past the limit, in an open
            // construct half the time, with an earlier error of another
            // phase inside it.
            let open = next(3);
            let count = 22 + next(20);
            match open {
                | 0 => {
                    lines.push(format!("void f{index}(void) {{\n  int v;"));
                    let other = (stopping + 1 + next(2)) % 3;
                    fragment(IN_FUNCTION[other], next(2), &mut lines);
                    for _ in 0..count {
                        fragment(IN_FUNCTION[stopping], next(2), &mut lines);
                    }
                    lines.push("}".to_owned());
                },
                | 1 if stopping == 0 => {
                    lines.push(format!("int a{index}[] = {{ missing{index},"));
                    for _ in 0..count {
                        fragment(FILE_SCOPE[0], next(2), &mut lines);
                    }
                    lines.push("1 };".to_owned());
                },
                | _ =>
                    for _ in 0..count {
                        fragment(FILE_SCOPE[stopping], next(2), &mut lines);
                    },
            }
            // Later errors of every phase.
            for _ in 0..next(4) {
                let phase = next(3);
                fragment(FILE_SCOPE[phase], next(2), &mut lines);
            }
            let file = format!("phases-{index:03}.c");
            fs::write(directory.join(&file), lines.join("\n") + "\n").unwrap();
            cases.push(Case {
                file,
                dir: directory.to_owned(),
                options: vec![
                    "--target=x86_64-unknown-linux-gnu".to_owned(),
                    "--diagnostic-format=clang".to_owned(),
                    "-Wall".to_owned(),
                ],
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
            // A fixture that sets its own limit pins what it cuts.
            .filter(|case: &Case| {
                !case.options.iter().any(|option| {
                    option.starts_with("-ferror-limit=") || option.starts_with("-fmax-errors=")
                })
            })
            .collect();
        let directory =
            std::env::temp_dir().join(format!("bcc-error-limit-corpus-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        cases.extend(generated(&directory));
        let generated = cases.len();
        cases.extend(generated_across_phases(&directory));
        let across_phases = cases.len() - generated;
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
        for index in 0..across_phases {
            drop(fs::remove_file(
                directory.join(format!("phases-{index:03}.c")),
            ));
        }
        drop(fs::remove_dir(&directory));
        let failures = failures.into_inner().unwrap();
        assert!(failures.is_empty(), "{}", failures.join("\n\n"));
        // The corpus reaches the limit often enough to test it.
        let cut = cut.into_inner();
        assert!(cut >= 20, "only {cut} inputs reached the limit");
    }

    /// Headers the units of [`mixed_unit`] include: a lexer batch with an
    /// error, an `#if` left open, `#line` in a header, macros defined late
    /// and a pragma that makes `#warning` an error.
    const MIXED_HEADERS: [(&str, &str); 5] = [
        (
            "hl.h",
            "#warning hdr-warn\nint hv = ` ;\nchar hc = '\\q';\n#error hdr-error\nchar *hs = \
             \"unterminated\n",
        ),
        (
            "hopen.h",
            "#if 1\n#warning in-open-header\nint hop = missing_hop;\n",
        ),
        (
            "hline.h",
            "#line 900 \"presumed-hline.c\"\n#error after-line-in-header\nint hl1 = ;\n",
        ),
        (
            "hmac.h",
            "#define LATE_BAD(x) x ## ## x\n#define LATE_OPEN 2 +\n#warning hmac\n",
        ),
        (
            "hprag.h",
            "#pragma clang diagnostic push\n#pragma clang diagnostic error \
             \"-W#warnings\"\n#warning promoted-in-header\n#pragma clang diagnostic pop\n",
        ),
    ];

    /// A unit of the review's invariant generator: diagnostics of every
    /// phase and every report point (labels, jumps into a variable length
    /// array's scope, `#pragma pack`, `_Pragma`, headers, `#line`,
    /// directives in macro arguments, unused and late entities), at file
    /// scope or in a function or initializer left open across them, with a
    /// fatal or late tail. The same `seed` gives the same unit.
    fn mixed_unit(seed: u64) -> String {
        const BOILER: &str = "#define ID(x) x\n#define CAT(a,b) a##b\n#define BADPASTE(a) a ## \
                              +\n#define OPENEXPR 1 +\n#define PE(s) \
                              _Pragma(#s)\n__attribute__((deprecated)) int old(void);\n";
        const TOP: &[&str] = &[
            "#error e{n}",
            "#warning w{n}",
            "#include \"hl.h\"",
            "#include \"hopen.h\"\n#endif",
            "#include \"hline.h\"",
            "#line {k} \"moved{n}.c\"",
            "#line {k}",
            "int pa{n} = BADPASTE(1);",
            "int oe{n} = OPENEXPR;",
            "int ma{n} = ID(\n#error inside-args-{n}\nmissing{n});",
            "int mw{n} = ID(\n#warning warn-in-args-{n}\n1);",
            "PE(GCC warning \"pragma-op-{n}\") int po{n};",
            "#pragma clang diagnostic push\n#pragma clang diagnostic ignored \"-Wunused-variable\"",
            "#pragma clang diagnostic pop",
            "#pragma clang diagnostic error \"-W#warnings\"",
            "#pragma GCC diagnostic error \"-Wcpp\"",
            "#pragma GCC diagnostic warning \"-Wcpp\"",
            "#pragma pack(push, 1)",
            "#pragma pack(pop)",
            "struct P{n} { char c; int i; }; _Static_assert(sizeof(struct P{n}) == 8, \
             \"pack{n}\");",
            "static int us{n};",
            "static void uf{n}(void) { }",
            "struct Inc{n} ti{n};",
            "int f{n}(void) { int unused{n}; return missing{n}; }",
            "int r{n}(int x) { if (x) return 1; }",
            "int d{n} = old();",
            "int bad{n} = ;",
            "int q{n}[2+];",
            "char cc{n} = '\\q';",
            "int z{n} = `;",
            "#include \"hmac.h\"",
            "int lb{n} = LATE_BAD(1);",
            "int lo{n} = LATE_OPEN;",
            "#include \"hprag.h\"",
            "#define REDEF 1\n#define REDEF 2",
            "#if 1 +\n#endif",
            "unsigned long long bi{n} = 1wb;",
            "void lab{n}(void) { l{n}: ; }",
            "int arr{n}[] = { missing{n}, 1 };",
            "void k{n}(void) { goto nowhere{n}; }",
            "void vla{n}(int m) { goto skip{n}; int v[m]; skip{n}: ; (void)v; }",
            "int sp{n}();",
            "struct SP{n} { int (*m)(); };",
            "int kr{n}(a) int a; { int unused{n}; return a; }",
            "int mp{n}(int p) { return (int)(\"s\" + p)[0]; }",
        ];
        const BODY: &[&str] = &[
            "int a{n} = ;",
            "missing{n};",
            "#error body-{n}",
            "#warning body-w{n}",
            "l{n}: ;",
            "int u{n};",
            "if (arg) { int v{n}; }",
            "int dd{n} = old();",
            "(void)ID(\n#error body-args-{n}\nmissing{n});",
            "int pp{n} = BADPASTE(2);",
            "goto nowhere{n};",
            "char c{n} = '\\q';",
            "arg + 1;",
            "#include \"hl.h\"",
            "int x{n} = OPENEXPR;",
            "unsigned uu{n} = 1; if (arg < uu{n}) (void)0;",
            "_Static_assert(0, \"sa{n}\");",
            "(void)(\"s\" + arg);",
            "(void)(int (*)())0;",
            "(void)(char *)(const char *)0;",
        ];
        const INIT: &[&str] = &[
            "ID(\n#error init-arg-{n}\n{k}),",
            "missing{n},",
            "{k},",
            "#error init-{n}",
            "#warning initw-{n}",
            "BADPASTE(3),",
        ];
        const TAILS: &[&str] = &[
            "",
            "#if 1\n#warning open-at-eof",
            "#error tail-error",
            "#include <surely-missing-hdr.h>",
            "int trailing = missing_trailing;",
            "#pragma clang diagnostic fatal \"-W#warnings\"\n#warning fatal-tail",
            "#pragma pack(push, 2)",
        ];
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % u64::try_from(bound).unwrap()).unwrap()
        };
        let fill = |text: &str, n: usize, k: usize| {
            text.replace("{n}", &n.to_string())
                .replace("{k}", &(k + 1).to_string())
        };
        let mut out = vec![BOILER.to_owned()];
        let shape = seed % 6;
        let count = 4 + next(57);
        let open_function = matches!(shape, 1 | 2);
        let open_initializer = shape == 3;
        if open_function {
            out.push("int g(int arg) {".to_owned());
        }
        if open_initializer {
            out.push("int big[] = { missing_first,".to_owned());
        }
        for n in 0..count {
            if open_initializer && next(2) == 0 {
                let fragment = INIT[next(INIT.len())];
                let k = next(99);
                out.push(fill(fragment, n, k));
                continue;
            }
            let body = open_function && next(10) < 7;
            let mut fragment = if body {
                BODY[next(BODY.len())]
            } else {
                TOP[next(TOP.len())]
            };
            if open_function && !body && !fragment.starts_with('#') {
                fragment = BODY[next(BODY.len())];
            }
            let k = next(500);
            out.push(fill(fragment, n, k));
        }
        if open_function {
            out.push(if shape == 1 { "}" } else { "return 0; }" }.to_owned());
        }
        if open_initializer {
            out.push("0 };".to_owned());
        }
        if shape == 4 {
            let early = "#error early\n".repeat(1 + next(40));
            out.insert(1, early);
        }
        if shape == 5 {
            let early = "int early_bad = ;\n".repeat(1 + next(40));
            out.insert(1, early);
        }
        out.push(TAILS[next(TAILS.len())].to_owned());
        out.join("\n") + "\n"
    }

    /// The diagnostics' first lines in Clang's or GCC's format, each with
    /// its severity, in order; Clang's `too many errors` line is left out,
    /// and a fatal error reads as an error.
    fn severity_lines(stderr: &str) -> Vec<(&'static str, String)> {
        stderr
            .lines()
            .filter(|line| !line.contains("too many errors emitted"))
            .filter_map(|line| {
                let severity = severity(line)?;
                Some((severity, line.replacen("fatal error:", "error:", 1)))
            })
            .collect()
    }

    /// What the limited run must print: the unlimited output's diagnostics
    /// cut where Clang's limit of `limit` errors (`gcc` false), GCC's
    /// `-fmax-errors=` (`gcc`) or `-Wfatal-errors` (`fatal`) cuts them, as
    /// the review's `inv.py` reads them. Under Clang a pragma's error
    /// (`[-Werror,`) does not become fatal.
    fn cut_at_limit(
        unlimited: &[(&'static str, String)],
        limit: usize,
        gcc: bool,
        fatal: bool,
    ) -> Vec<String> {
        let mut out = Vec::new();
        let mut errors = 0;
        for (severity, line) in unlimited {
            let error = *severity != "warning";
            if fatal && !gcc && *severity == "error" && line.contains("[-Werror,") {
                out.push(line.clone());
                continue;
            }
            if *severity == "error" && !gcc && !fatal && errors == limit {
                break;
            }
            if error {
                errors += 1;
            }
            out.push(line.clone());
            if error && (gcc || fatal) && errors == limit {
                break;
            }
            if *severity == "fatal error" {
                break;
            }
        }
        out
    }

    /// The error limit and `-Wfatal-errors` only cut the output: for units
    /// of every shape the review's generator makes ([`mixed_unit`]), under
    /// both identities, the limited output is the unlimited output cut
    /// where the limit or the first error cuts it.
    #[test]
    fn mixed_units_are_cut_where_the_unlimited_output_is() {
        let directory =
            std::env::temp_dir().join(format!("bcc-mixed-units-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        for (name, text) in MIXED_HEADERS {
            fs::write(directory.join(name), text).unwrap();
        }
        let seeds = 0..240_u64;
        for seed in seeds.clone() {
            fs::write(directory.join(format!("mixed-{seed}.c")), mixed_unit(seed)).unwrap();
        }
        let run = |arguments: &[&str], file: &str| -> String {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(arguments)
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdlibinc",
                    "-fsyntax-only",
                    "-Wall",
                    "-Wextra",
                    "-Wstrict-prototypes",
                    "-Wmissing-prototypes",
                    "-Wcast-qual",
                    file,
                ])
                .current_dir(&directory)
                .env("NO_COLOR", "1")
                .env("RUST_BACKTRACE", "0")
                .env_remove("CPATH")
                .env_remove("C_INCLUDE_PATH")
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
        };
        let next = AtomicUsize::new(0);
        let failures = Mutex::new(Vec::new());
        let seeds: Vec<u64> = seeds.collect();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                drop(scope.spawn(|| {
                    while let Some(&seed) = seeds.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let file = format!("mixed-{seed}.c");
                        for gcc in [false, true] {
                            let mode = if gcc { "--gcc-mode" } else { "--clang-mode" };
                            let unlimited_flag = if gcc {
                                "-fmax-errors=0"
                            } else {
                                "-ferror-limit=0"
                            };
                            let unlimited = severity_lines(&run(&[mode, unlimited_flag], &file));
                            let limits: [(String, usize, bool); 3] = [
                                (
                                    if gcc {
                                        "-fmax-errors=1"
                                    } else {
                                        "-ferror-limit=1"
                                    }
                                    .to_owned(),
                                    1,
                                    false,
                                ),
                                (
                                    if gcc {
                                        "-fmax-errors=5"
                                    } else {
                                        "-ferror-limit=5"
                                    }
                                    .to_owned(),
                                    5,
                                    false,
                                ),
                                ("-Wfatal-errors".to_owned(), 1, true),
                            ];
                            for (flag, limit, fatal) in limits {
                                let mut arguments = vec![mode, flag.as_str()];
                                if fatal {
                                    arguments.push(unlimited_flag);
                                }
                                let found: Vec<String> = severity_lines(&run(&arguments, &file))
                                    .into_iter()
                                    .map(|(_, line)| line)
                                    .collect();
                                let wanted = cut_at_limit(&unlimited, limit, gcc, fatal);
                                if found != wanted {
                                    failures.lock().unwrap().push(format!(
                                        "seed {seed} {mode} {flag}:\nfound {found:#?}\nwanted \
                                         {wanted:#?}"
                                    ));
                                }
                            }
                        }
                    }
                }));
            }
        });
        drop(fs::remove_dir_all(&directory));
        let failures = failures.into_inner().unwrap();
        assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    }
}
