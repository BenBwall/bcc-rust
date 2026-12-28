//! Calling conventions against what the reference compilers apply, as
//! `scripts/calling_convention_effects.py` measured it from their code
//! (`attributes/catalog/conventions.rs`): bcc implements no convention but
//! the target's own, so under each identity a convention its compiler
//! applies on the target is refused by name, and one it does not apply
//! compiles to exactly the program without the attribute.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests own command inputs and captured output."
)]
mod tests {
    use std::process::{
        Command,
        Output,
    };

    const TABLE: &str = include_str!(
        "../../src/translation_phases/semantic_analysis/attributes/catalog/conventions.rs"
    );
    const PROBE: &str = include_str!("../fixtures/semantic/convention-probe.c");
    /// The table's target bits, in order, with bcc's spelling of each.
    const TARGETS: [(&str, &str); 6] = [
        ("LINUX_GNU", "x86_64-unknown-linux-gnu"),
        ("LINUX_MUSL", "x86_64-unknown-linux-musl"),
        ("WINDOWS_GNU", "x86_64-w64-windows-gnu"),
        ("WINDOWS_MSVC", "x86_64-pc-windows-msvc"),
        ("WASM32", "wasm32-unknown-unknown"),
        ("WASI", "wasm32-wasip1"),
    ];
    /// The targets GCC 14 was measured on.
    const GCC_TARGETS: [&str; 2] = ["LINUX_GNU", "LINUX_MUSL"];
    /// The written form of the conventions that take an argument.
    const ARGUMENTS: [(&str, &str); 2] = [("regparm", "regparm(2)"), ("pcs", "pcs(\"aapcs\")")];

    /// How the table's spellings are written around a convention; the
    /// Microsoft keyword (`__vectorcall`) with Microsoft's extensions.
    const SPELLINGS: [(&str, &str, &str); 4] = [
        ("GNU", "__attribute__((", "))"),
        ("GNU_SCOPE", "[[gnu::", "]]"),
        ("CLANG_SCOPE", "[[clang::", "]]"),
        ("KEYWORD", "__", ""),
    ];

    /// Each row of the table: the convention, its spelling and its Clang and
    /// GCC target sets. rustfmt wraps a long row over several lines, so the
    /// rows are read from the block with its whitespace collapsed.
    fn rows() -> Vec<(String, String, String, String)> {
        let block = TABLE
            .split("// convention-effects:start")
            .nth(1)
            .and_then(|rest| rest.split("// convention-effects:end").next())
            .expect("the table has its markers");
        let joined = block.split_whitespace().collect::<Vec<_>>().join(" ");
        joined
            .split('(')
            .filter_map(|row| {
                let row = row.trim().strip_suffix(',')?.trim_end().strip_suffix(')')?;
                let row = row.trim_end().trim_end_matches(',');
                let (name, rest) = row.strip_prefix('"')?.split_once("\", ")?;
                let (spelling, rest) = rest.split_once(", ")?;
                let (clang, gcc) = rest.split_once(", ")?;
                Some((
                    name.to_owned(),
                    spelling.to_owned(),
                    clang.to_owned(),
                    gcc.trim().to_owned(),
                ))
            })
            .collect()
    }

    #[test]
    fn conventions_are_refused_where_their_compiler_applies_them_and_plain_elsewhere() {
        let rows = rows();
        assert!(rows.len() >= 3 * 20, "{rows:?}");
        let mut failures = Vec::new();
        for (target_bit, target) in TARGETS {
            for (identity, gcc) in [("clang", false), ("gcc", true)] {
                if gcc && !GCC_TARGETS.contains(&target_bit) {
                    continue;
                }
                let plain = bcc(identity, target, &PROBE.replace("ATTR", ""), false);
                let plain_microsoft = bcc(identity, target, &PROBE.replace("ATTR", ""), true);
                assert_eq!(
                    plain.status.code(),
                    Some(0),
                    "{target}: {}",
                    text(&plain.stderr)
                );
                for (name, spelling, clang_bits, gcc_bits) in &rows {
                    // GCC knows no convention keyword: its identity keeps
                    // its own rule for bcc's (`check_ms_modifier`).
                    let keyword = spelling == "KEYWORD";
                    if keyword && gcc {
                        continue;
                    }
                    let plain = if keyword { &plain_microsoft } else { &plain };
                    let on_target = |bits: &str| bits.split(" | ").any(|bit| bit == target_bit);
                    // A call needs what GCC applies: a convention Clang
                    // applies nowhere but GCC applies in this spelling
                    // (`no_callee_saved_registers` but for `[[clang::]]`)
                    // Clang's own build miscompiles, so bcc refuses it by
                    // name under the Clang identity on every target (GCC is
                    // measured on x86-64 Linux only).
                    let applied = if gcc {
                        on_target(gcc_bits)
                    } else {
                        on_target(clang_bits) || (clang_bits == "0" && gcc_bits != "0")
                    };
                    let written = ARGUMENTS
                        .iter()
                        .find(|(convention, _)| convention == name)
                        .map_or(name.as_str(), |(_, written)| written);
                    let (_, open, close) = SPELLINGS
                        .iter()
                        .find(|(table, ..)| table == spelling)
                        .expect("a known spelling");
                    let output = bcc(
                        identity,
                        target,
                        &PROBE.replace("ATTR", &format!("{open}{written}{close}")),
                        keyword,
                    );
                    let stderr = text(&output.stderr);
                    let refused = output.status.code() == Some(1)
                        && (stderr.contains("calling conventions")
                            || stderr.contains(name.as_str()));
                    let ok = if applied {
                        refused
                    } else {
                        output.status.code() == Some(0) && output.stdout == plain.stdout
                    };
                    if !ok {
                        failures.push(format!(
                            "{name} {spelling} {target} {identity} applied={applied}: {stderr}"
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Clang takes `device_kernel` for a declaration's attribute: written
    /// only in a cast's type name it warns that it ignored it and calls
    /// through an ordinary pointer, on every target, where bcc refused the
    /// unit (`review3/D/d5-dk.c`).
    #[test]
    fn device_kernel_in_a_cast_is_ignored_as_clang_ignores_it() {
        let cast = |attribute: &str| {
            format!(
                "extern void *get(void);\nint t(void) {{ return ((int ({attribute} \
                 *)(int))get())(1); }}\n"
            )
        };
        for (_, target) in TARGETS {
            let plain = bcc("clang", target, &cast(""), false);
            let kernel = bcc(
                "clang",
                target,
                &cast("__attribute__((device_kernel))"),
                false,
            );
            assert_eq!(
                kernel.status.code(),
                Some(0),
                "{target}: {}",
                text(&kernel.stderr)
            );
            assert_eq!(text(&kernel.stdout), text(&plain.stdout), "{target}");
        }
    }

    /// GCC's `strub("at-calls")`, and `strub` without an argument on a
    /// function or a function type, pass the function a hidden watermark:
    /// refused by name under GCC's identity. The other modes, and `strub`
    /// on a variable, leave every call as it is in GCC 14's code, and bcc
    /// compiles them as though the attribute were absent. Clang does not
    /// know the attribute, and its code passes no watermark: under its
    /// identity every form compiles as though absent.
    #[test]
    fn strub_is_refused_where_it_changes_calls() {
        let target = "x86_64-unknown-linux-gnu";
        let changed = [
            "__attribute__((strub(\"at-calls\"))) int f(int a) { return a; }",
            "__attribute__((strub)) int f(int a) { return a; }",
            "__attribute__((strub(\"at-calls\"))) int f(int); int g(void) { return f(1); }",
            "typedef int __attribute__((strub)) t(int); extern t *p; int g(void) { return p(1); }",
            "int (*p)(int) __attribute__((strub(\"at-calls\"))); int g(void) { return p(1); }",
            "extern void *q; int g(void) { return ((int (__attribute__((strub)) *)(int))q)(1); }",
            "[[gnu::strub(\"at-calls\")]] int f(int a) { return a; }",
        ];
        let kept = [
            (
                "__attribute__((strub(\"internal\"))) int f(int a) { return a; }",
                "int f(int a) { return a; }",
            ),
            (
                "__attribute__((strub(\"callable\"))) int f(int a) { return a; }",
                "int f(int a) { return a; }",
            ),
            (
                "__attribute__((strub(\"disabled\"))) int f(int a) { return a; }",
                "int f(int a) { return a; }",
            ),
            (
                "__attribute__((strub)) int v; int g(void) { return v; }",
                "int v; int g(void) { return v; }",
            ),
            (
                "[[clang::strub]] int f(int a) { return a; }",
                "int f(int a) { return a; }",
            ),
        ];
        for source in changed {
            let output = bcc("clang", target, source, false);
            assert_eq!(
                output.status.code(),
                Some(0),
                "clang: {source}: {}",
                text(&output.stderr)
            );
        }
        for identity in ["gcc", "clang"] {
            for source in changed.iter().filter(|_| identity == "gcc") {
                let output = bcc(identity, target, source, false);
                let stderr = text(&output.stderr);
                assert_eq!(
                    output.status.code(),
                    Some(1),
                    "{identity}: {source}: {stderr}"
                );
                assert!(stderr.contains("`strub`"), "{identity}: {source}: {stderr}");
            }
            for (source, plain) in kept {
                let output = bcc(identity, target, source, false);
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{identity}: {source}: {}",
                    text(&output.stderr)
                );
                assert_eq!(
                    text(&output.stdout),
                    text(&bcc(identity, target, plain, false).stdout),
                    "{identity}: {source}"
                );
            }
        }
    }

    /// bcc's IR of `source` for `target` under `identity`.
    fn bcc(identity: &str, target: &str, source: &str, microsoft: bool) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(microsoft.then_some("-fms-extensions"))
            .args([
                &format!("--target={target}"),
                &format!("--compiler-identity={identity}"),
                "-ffreestanding",
                "-std=gnu23",
                "-w",
                "--emit=ir",
                "--input",
                source,
            ])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap()
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }
}
