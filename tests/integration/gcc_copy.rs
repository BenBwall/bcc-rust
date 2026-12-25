//! GCC's `copy` under its identity, against GCC 14's effect, case by case
//! (`tests/fixtures/semantic/gcc-copy-effects.list`, which
//! `scripts/gcc_copy_effects.py` records from GCC 14's assembly): bcc gives
//! each case GCC's layout values or symbol facts, or refuses the unit
//! naming `copy`; a case in a type position, where GCC ignores `copy`
//! without a word, compiles without one too. Nothing differs silently.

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

    #[test]
    fn copy_gives_gcc_14_s_effect_or_is_refused_by_name() {
        let mut failures = Vec::new();
        let (mut matched, mut refused) = (0, 0);
        for block in CASES.split("=== ").skip(1) {
            let (name, rest) = block.split_once('\n').unwrap();
            let (source, expected) = rest.split_once("--- gcc\n").unwrap();
            let expected: Vec<&str> = expected.lines().collect();
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    "--compiler-identity=gcc",
                    "-std=gnu2x",
                    "-S",
                    "--backend=native",
                    "-o",
                    "-",
                    "--input",
                    source,
                ])
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE")
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            let assembly = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
            let silent = name.starts_with("silent.");
            if output.status.code() != Some(0) {
                if !silent && stderr.contains("'copy' attribute not yet supported here") {
                    refused += 1;
                } else {
                    failures.push(format!("{name}: {stderr}"));
                }
                continue;
            }
            if silent && stderr.contains("copy") {
                failures.push(format!("{name}: GCC is silent: {stderr}"));
                continue;
            }
            let found = if name.starts_with("symbol.") {
                symbol_facts(&assembly)
            } else {
                let count = expected[0].split(' ').count() - 1;
                layout_values(&assembly, count).map_or_else(Vec::new, |values| {
                    vec![format!(
                        "values {}",
                        values
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(" ")
                    )]
                })
            };
            if found == expected {
                matched += 1;
            } else {
                failures.push(format!("{name}: GCC {expected:?}, bcc {found:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        // The cases cover both outcomes.
        assert!(
            matched > 400 && refused > 150,
            "{matched} matched, {refused} refused"
        );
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
                | ".comm" => {
                    let fields: Vec<&str> = rest.split(',').map(str::trim).collect();
                    if let Some(fact) = facts.get_mut(fields[0]) {
                        fact.0 = Some("COMMON".to_owned());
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
