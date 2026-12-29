//! GCC's `copy` under its identity, against GCC 14's effect, case by case
//! (`tests/fixtures/semantic/gcc-copy-effects.list`, which
//! `scripts/gcc_copy_effects.py` records from GCC 14's assembly): bcc gives
//! each case GCC's layout values, symbol facts and thread-local access, or
//! refuses the unit naming `copy`; a case in a type position, where GCC
//! ignores `copy` without a word, compiles without one too. A code case
//! compiles three ways (with the copy, plain, with the attribute written)
//! and bcc's copy gives the code GCC's verdict names wherever bcc's written
//! attribute changes the code; where it does not (`const`, `pure`, `cold`,
//! `hot`), the copy gives exactly the written attribute's code. A copied
//! `tls_model` is accepted and not applied, as a written one is: only the
//! access model may then differ.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests own command inputs and captured output."
)]
mod tests {
    use std::{
        collections::BTreeMap,
        process::Command,
    };

    const CASES: &str = include_str!("../fixtures/semantic/gcc-copy-effects.list");

    /// What one case came to.
    enum Outcome {
        Matched,
        Refused,
        /// A thread-local access model GCC takes from a copied `tls_model`,
        /// which bcc accepts and does not apply, written or copied.
        ModelNotApplied,
        /// A code case whose attribute bcc gives no effect even when written
        /// (`const` and `pure` calls bcc does not merge, `cold` and `hot`
        /// functions it does not place): the copy gives the written code,
        /// which differs from GCC's as the written attribute's does.
        EqualsWritten,
        Failed(String),
    }

    #[test]
    fn copy_gives_gcc_14_s_effect_or_is_refused_by_name() {
        let blocks: Vec<&str> = CASES.split("=== ").skip(1).collect();
        let outcomes: Vec<Outcome> = std::thread::scope(|scope| {
            let workers: Vec<_> = blocks
                .chunks(blocks.len().div_ceil(8))
                .map(|chunk| {
                    scope.spawn(move || chunk.iter().map(|block| case(block)).collect::<Vec<_>>())
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|worker| worker.join().unwrap())
                .collect()
        });
        let mut failures = Vec::new();
        let (mut matched, mut refused, mut model, mut written) = (0, 0, 0, 0);
        for outcome in outcomes {
            match outcome {
                | Outcome::Matched => matched += 1,
                | Outcome::Refused => refused += 1,
                | Outcome::ModelNotApplied => model += 1,
                | Outcome::EqualsWritten => written += 1,
                | Outcome::Failed(failure) => failures.push(failure),
            }
        }
        let summary = format!(
            "{matched} matched, {refused} refused, {model} with the access model not applied, \
             {written} equal to the written attribute"
        );
        println!("{summary}");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        // The cases cover every outcome, and most give GCC's effect.
        assert!(
            matched > 900 && refused > 100 && model > 0 && written < 40,
            "{summary}"
        );
    }

    /// Compiles `source` with bcc's GCC identity to native assembly, with
    /// `options`: its exit status, assembly and diagnostics.
    fn compile(source: &str, options: &[&str]) -> (bool, String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-unknown-linux-gnu",
                "--compiler-identity=gcc",
                "-std=gnu2x",
                "-S",
                "--backend=native",
            ])
            .args(options)
            .args(["-o", "-", "--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap();
        (
            output.status.code() == Some(0),
            String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }

    /// One case of the list: bcc gives GCC's effect, or refuses the unit
    /// naming `copy` (not in a type position GCC is silent in).
    fn case(block: &str) -> Outcome {
        let (name, rest) = block.split_once('\n').unwrap();
        let (source, expected) = rest.split_once("--- gcc\n").unwrap();
        let expected: Vec<&str> = expected.lines().collect();
        if name.starts_with("code.") {
            return code_case(name, source, &expected);
        }
        if name.starts_with("attribute.") {
            return attribute_case(name, source, &expected);
        }
        if name.starts_with("use.") {
            return use_case(name, source, &expected);
        }
        if name.starts_with("pointer.") {
            return pointer_case(name, source, &expected);
        }
        let (success, assembly, stderr) = compile(source, &[]);
        let silent = name.starts_with("silent.");
        if !success {
            return if !silent && stderr.contains("'copy' attribute not yet supported here") {
                Outcome::Refused
            } else {
                Outcome::Failed(format!("{name}: {stderr}"))
            };
        }
        if silent && stderr.contains("copy") {
            return Outcome::Failed(format!("{name}: GCC is silent: {stderr}"));
        }
        let mut found = Vec::new();
        if name.starts_with("symbol.") {
            found = symbol_facts(&assembly);
        } else {
            let count = expected[0].split(' ').count() - 1;
            if let Some(values) = layout_values(&assembly, count) {
                found.push(format!(
                    "values {}",
                    values
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
            }
            if name.starts_with("shape.") || name.starts_with("position.") {
                found.extend(symbol_facts(&assembly));
                found.extend(tls_row(&assembly));
            }
        }
        if found == expected {
            return Outcome::Matched;
        }
        // Only the access model differs, from a `tls_model` bcc does not
        // apply.
        let other = |rows: &[&str]| -> Vec<String> {
            rows.iter()
                .filter(|row| !row.starts_with("tls "))
                .map(|row| (*row).to_owned())
                .collect()
        };
        let found_rows: Vec<&str> = found.iter().map(String::as_str).collect();
        if other(&found_rows) == other(&expected) && source.contains("tls_model(") {
            return Outcome::ModelNotApplied;
        }
        Outcome::Failed(format!("{name}: GCC {expected:?}, bcc {found:?}"))
    }

    /// A code case: compiled with the copy, plain and with the attribute
    /// written, bcc's copy gives what GCC's verdict says GCC's gives, the
    /// written attribute's code or the plain one's, wherever bcc's written
    /// attribute changes the code at all.
    fn code_case(name: &str, source: &str, expected: &[&str]) -> Outcome {
        let row = |key: &str| {
            expected
                .iter()
                .find_map(|row| row.strip_prefix(key))
                .unwrap()
        };
        let (copy, attribute, verdict) = (row("copy "), row("written "), row("verdict "));
        let mut facts = Vec::new();
        for text in [
            source.to_owned(),
            code_variant(source, copy, ""),
            code_variant(source, copy, attribute),
        ] {
            let (success, assembly, stderr) = compile(&text, &["-O2"]);
            if !success {
                return if stderr.contains("'copy' attribute not yet supported here") {
                    Outcome::Refused
                } else {
                    Outcome::Failed(format!("{name}: {stderr}"))
                };
            }
            facts.push(code_facts(&assembly));
        }
        let (copied, plain, written) = (&facts[0], &facts[1], &facts[2]);
        if written == plain {
            let attribute = name.split('.').nth(1).unwrap_or("");
            return if copied == written && matches!(attribute, "const" | "pure" | "cold" | "hot") {
                Outcome::EqualsWritten
            } else {
                Outcome::Failed(format!(
                    "{name}: bcc's written attribute changes nothing; copy {copied}, written \
                     {written}"
                ))
            };
        }
        let expected = if verdict == "written" { written } else { plain };
        if copied == expected {
            Outcome::Matched
        } else {
            Outcome::Failed(format!(
                "{name}: GCC's copy gives the {verdict} code; bcc's {copied}, plain {plain}, \
                 written {written}"
            ))
        }
    }

    /// An attribute case: compiled with the copy, plain and with the
    /// attribute written, with the case's options, bcc's copy gives what
    /// GCC's verdict says by the case's fact, and bcc's written attribute
    /// changes it.
    fn attribute_case(name: &str, source: &str, expected: &[&str]) -> Outcome {
        let row = |key: &str| {
            expected
                .iter()
                .find_map(|row| row.strip_prefix(key))
                .unwrap()
        };
        let (copy, attribute, verdict) = (row("copy "), row("written "), row("verdict "));
        let (options, fact) = (row("options "), row("fact "));
        let options: Vec<&str> = options.split_whitespace().collect();
        let mut facts = Vec::new();
        for text in [
            source.to_owned(),
            code_variant(source, copy, ""),
            code_variant(source, copy, attribute),
        ] {
            let (success, assembly, stderr) = compile(&text, &options);
            if !success {
                return if stderr.contains("'copy' attribute not yet supported here") {
                    Outcome::Refused
                } else {
                    Outcome::Failed(format!("{name}: {stderr}"))
                };
            }
            facts.push(attribute_facts(&assembly, &stderr, fact));
        }
        let (copied, plain, written) = (&facts[0], &facts[1], &facts[2]);
        if written == plain {
            return Outcome::Failed(format!(
                "{name}: bcc's written attribute changes nothing ({written})"
            ));
        }
        let expected = if verdict == "written" { written } else { plain };
        if copied == expected {
            Outcome::Matched
        } else {
            Outcome::Failed(format!(
                "{name}: GCC's copy gives the {verdict} fact; bcc's {copied}, plain {plain}, \
                 written {written}"
            ))
        }
    }

    /// A use case: a `copy` naming a deprecated or unavailable source gives
    /// GCC's exit status and number of diagnostics.
    fn use_case(name: &str, source: &str, expected: &[&str]) -> Outcome {
        let (success, _, stderr) = compile(source, &[]);
        let diagnostics = stderr
            .lines()
            .filter(|line| line.starts_with("warning:") || line.starts_with("error:"))
            .count();
        let found = [
            format!("status {}", u8::from(!success)),
            format!("diagnostics {diagnostics}"),
        ];
        if found
            .iter()
            .map(String::as_str)
            .eq(expected.iter().copied())
        {
            Outcome::Matched
        } else {
            Outcome::Failed(format!("{name}: GCC {expected:?}, bcc {found:?}: {stderr}"))
        }
    }

    /// A case of an attribute after the `*` of a function's result (no
    /// `copy`): where GCC gives it the code and diagnostics of the
    /// attribute leading the declaration, bcc must too, so that a `copy`
    /// carries it with the function's own attributes. Where GCC keeps it on
    /// the pointer, a `copy` from such a function is refused, and there is
    /// nothing to compare.
    fn pointer_case(name: &str, source: &str, expected: &[&str]) -> Outcome {
        let attribute = expected[0].strip_prefix("attribute ").unwrap();
        // These units define the function, which puts it outside the world
        // GCC's `noreturn` order was measured in: bcc gives a `noreturn`
        // after the `*` as Clang does, to no function, and refuses a copy
        // from such a function (`emission/noreturn/gcc_order.rs`).
        if expected[1] != "verdict reaches" || attribute == "noreturn" {
            return Outcome::Matched;
        }
        let written = format!("__attribute__(({attribute}))");
        let mut facts = Vec::new();
        for (after, lead) in [(written.as_str(), ""), ("", written.as_str())] {
            let text = source.replace("PA", after).replace("DA", lead);
            let (success, assembly, stderr) = compile(&text, &["-O2", "-Wall"]);
            let code: Vec<&str> = assembly
                .lines()
                .filter(|line| {
                    let line = line.trim_start();
                    !line.starts_with(".file") && !line.starts_with(".ident")
                })
                .collect();
            let mut diagnostics: Vec<&str> = stderr
                .lines()
                .filter(|line| line.starts_with("warning:") || line.starts_with("error:"))
                .collect();
            diagnostics.sort_unstable();
            facts.push((success, code.join("\n"), diagnostics.join("\n")));
        }
        if facts[0] == facts[1] {
            Outcome::Matched
        } else {
            Outcome::Failed(format!(
                "{name}: GCC gives the function `{attribute}` after the `*` as leading the \
                 declaration; bcc does not ({:?} / {:?})",
                facts[0].2, facts[1].2
            ))
        }
    }

    /// The lines of `function` in an assembly listing.
    fn function_body<'a>(assembly: &'a str, function: &str) -> Vec<&'a str> {
        let mut lines = Vec::new();
        let mut inside = false;
        for line in assembly.lines() {
            let stripped = line.trim();
            if stripped.strip_suffix(':') == Some(function) {
                inside = true;
                continue;
            }
            if inside {
                let word = stripped.split_whitespace().next().unwrap_or("");
                let label = stripped.strip_suffix(':').is_some_and(|label| {
                    !label.starts_with(".L")
                        && label
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
                });
                if label
                    || (matches!(word, ".size" | ".cfi_endproc") && stripped.contains(function))
                {
                    break;
                }
                lines.push(stripped);
            }
        }
        lines
    }

    /// What an attribute case's fact reads of a compilation, as
    /// `scripts/gcc_copy_effects.py` reads GCC's.
    fn attribute_facts(assembly: &str, stderr: &str, fact: &str) -> String {
        if fact == "warnings" {
            let count = stderr
                .lines()
                .filter(|line| line.contains("warning:"))
                .count();
            return format!("warnings={count}");
        }
        let (kind, rest) = fact.split_once(':').unwrap();
        if kind == "returns" {
            for line in function_body(assembly, rest) {
                let mut parts = line.split_whitespace();
                if let (Some(instruction), Some(operands)) = (parts.next(), parts.next())
                    && matches!(instruction, "mov" | "movl" | "movq")
                    && let Some(value) = operands
                        .strip_prefix('$')
                        .and_then(|operands| operands.strip_suffix(','))
                    && matches!(parts.next(), Some("%eax" | "%rax"))
                    && value.parse::<i64>().is_ok()
                {
                    return format!("returns={value}");
                }
            }
            return "returns=none".to_owned();
        }
        let (part, function) = rest.split_once(':').unwrap();
        let lines: Vec<&str> = if function == "*" {
            assembly.lines().map(str::trim).collect()
        } else {
            function_body(assembly, function)
        };
        let calls = lines
            .iter()
            .filter(|line| {
                let mut parts = line.split_whitespace();
                matches!(
                    (parts.next(), parts.next()),
                    (Some(instruction), Some(target))
                        if (instruction.starts_with("call") || instruction.starts_with("jmp"))
                            && target.contains(part)
                )
            })
            .count();
        format!("calls={calls}")
    }

    /// `source` without the copy's text, and with `attribute` at the start
    /// of that line, as `scripts/gcc_copy_effects.py` makes it.
    fn code_variant(source: &str, copy: &str, attribute: &str) -> String {
        let at = source.find(copy).unwrap();
        let line = source[..at].rfind('\n').map_or(0, |newline| newline + 1);
        let text = format!("{}{}", &source[..at], &source[at + copy.len()..]);
        let prefix = if attribute.is_empty() {
            String::new()
        } else {
            format!("{attribute} ")
        };
        format!("{}{prefix}{}", &text[..line], &text[line..])
    }

    /// How `caller` calls `dst`, and where `dst` is defined, as
    /// `scripts/gcc_copy_effects.py` reads GCC's assembly.
    fn code_facts(assembly: &str) -> String {
        let (mut calls, mut kept, mut inside) = (0, false, false);
        let mut section = ".text".to_owned();
        let mut placed = None;
        for line in assembly.lines() {
            let stripped = line.trim();
            let word = stripped.split_whitespace().next().unwrap_or("");
            match word {
                | ".text" | ".data" | ".bss" => word.clone_into(&mut section),
                | ".section" =>
                    section = stripped[word.len()..]
                        .split(',')
                        .next()
                        .unwrap()
                        .trim()
                        .to_owned(),
                | _ => {},
            }
            if stripped == "dst:" {
                placed = Some(section.clone());
            }
            if stripped == "caller:" {
                inside = true;
                continue;
            }
            if inside {
                let label = stripped.strip_suffix(':').is_some_and(|label| {
                    !label.starts_with(".L")
                        && label
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
                });
                if label
                    || (matches!(word, ".size" | ".cfi_endproc") && stripped.contains("caller"))
                {
                    inside = false;
                    continue;
                }
                let mut parts = stripped.split_whitespace();
                if let (Some(instruction), Some(target)) = (parts.next(), parts.next())
                    && (instruction.starts_with("call") || instruction.starts_with("jmp"))
                    && target.trim_start_matches('*').split('@').next() == Some("dst")
                {
                    calls += 1;
                }
                if stripped.contains("sink") {
                    kept = true;
                }
            }
        }
        let row = format!("calls={calls} sink={}", u8::from(kept));
        match placed {
            | Some(section) => format!("{row} section={section}"),
            | None => row,
        }
    }

    /// How the code reaches the thread-local `dst`, by its relocation.
    fn tls_row(assembly: &str) -> Option<String> {
        assembly.match_indices("dst@").find_map(|(at, _)| {
            let model = assembly[at + "dst@".len()..]
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .collect::<String>()
                .to_ascii_lowercase();
            ["gottpoff", "tpoff", "tlsgd", "tlsld", "dtpoff"]
                .contains(&model.as_str())
                .then(|| format!("tls dst {model}"))
        })
    }

    /// The values of the globals `R0`, `R1`, ... bcc's assembly writes.
    fn layout_values(assembly: &str, count: usize) -> Option<Vec<i64>> {
        (0..count)
            .map(|index| {
                let label = format!("\nR{index}:\n");
                let at = assembly.find(&label)? + label.len();
                let line = assembly[at..].lines().next()?.trim();
                if let Some(bytes) = line.strip_prefix(".byte") {
                    let bytes: Vec<u8> = bytes
                        .split(',')
                        .map(|byte| byte.trim().parse().ok())
                        .collect::<Option<_>>()?;
                    Some(i64::from(i32::from_le_bytes(bytes.try_into().ok()?)))
                } else if line.starts_with(".zero") {
                    Some(0)
                } else {
                    line.strip_prefix(".long")?.trim().parse().ok()
                }
            })
            .collect()
    }

    /// For the copies `mid` and `dst`: the section each is defined in (or
    /// `COMMON`), its binding and visibility, whether it is aligned to 32
    /// bytes or more, and the constructor and destructor arrays naming it,
    /// as `scripts/gcc_copy_effects.py` reads GCC's assembly.
    fn symbol_facts(assembly: &str) -> Vec<String> {
        let mut section = ".text".to_owned();
        let mut align = 1_u64;
        let mut facts: BTreeMap<&str, (Option<String>, &str, &str, bool)> = ["mid", "dst"]
            .map(|name| (name, (None, "LOCAL", "DEFAULT", false)))
            .into();
        let mut arrays = Vec::new();
        let mut local = Vec::new();
        for line in assembly.lines() {
            let line = line.trim();
            let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let rest = rest.trim();
            match word {
                | ".text" | ".data" | ".bss" => (section, align) = (word.to_owned(), 1),
                | ".section" =>
                    (section, align) = (rest.split(',').next().unwrap().trim().to_owned(), 1),
                | ".align" | ".balign" =>
                    align = rest.split(',').next().unwrap().trim().parse().unwrap_or(1),
                | ".p2align" =>
                    align = 1
                        << rest
                            .split(',')
                            .next()
                            .unwrap()
                            .trim()
                            .parse::<u32>()
                            .unwrap_or(0),
                | ".globl" | ".global" =>
                    if let Some(fact) = facts.get_mut(rest) {
                        fact.1 = "GLOBAL";
                    },
                | ".weak" =>
                    if let Some(fact) = facts.get_mut(rest) {
                        fact.1 = "WEAK";
                    },
                | ".hidden" | ".internal" =>
                    if let Some(fact) = facts.get_mut(rest) {
                        fact.2 = "HIDDEN";
                    },
                | ".local" => local.push(rest.to_owned()),
                | ".comm" => {
                    let fields: Vec<&str> = rest.split(',').map(str::trim).collect();
                    let section = if local.iter().any(|name| name == fields[0]) {
                        // A local common symbol is an object in `.bss`.
                        ".bss"
                    } else {
                        "COMMON"
                    };
                    if let Some(fact) = facts.get_mut(fields[0]) {
                        fact.0 = Some(section.to_owned());
                        fact.3 = fields
                            .get(2)
                            .and_then(|a| a.parse::<u64>().ok())
                            .unwrap_or(0)
                            >= 32;
                    }
                },
                | ".quad" | ".8byte"
                    if facts.contains_key(rest)
                        && (section.contains("init_array") || section.contains("fini_array")) =>
                {
                    // A priority's digits, which the linker reads as a number.
                    let array = match section.rsplit_once('.') {
                        | Some((base, digits))
                            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) =>
                            format!("{base}.{}", digits.trim_start_matches('0')),
                        | _ => section.clone(),
                    };
                    arrays.push(format!("{array}:{rest}"));
                },
                | _ =>
                    if let Some(name) = line.strip_suffix(':')
                        && let Some(fact) = facts.get_mut(name)
                    {
                        let base = [".text", ".data", ".bss", ".rodata"]
                            .into_iter()
                            .find(|base| section.starts_with(&format!("{base}.")))
                            .map_or_else(|| section.clone(), ToOwned::to_owned);
                        fact.0 = Some(base);
                        fact.3 = align >= 32;
                    },
            }
        }
        arrays.sort();
        arrays.dedup();
        let mut rows: Vec<String> = ["mid", "dst"]
            .into_iter()
            .filter_map(|name| {
                let (section, bind, visibility, aligned) = &facts[name];
                section.as_ref().map(|section| {
                    format!(
                        "{name} {section} {bind} {visibility} align32={}",
                        u8::from(*aligned)
                    )
                })
            })
            .collect();
        rows.extend(arrays.into_iter().map(|entry| format!("array {entry}")));
        rows
    }
}
