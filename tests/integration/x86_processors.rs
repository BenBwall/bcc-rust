//! `-march=` and `-mtune=` with every processor the pinned Clang and GCC
//! 14.2 take: bcc's predefined processor macros and the macros of the
//! features it implements equal the reference compiler's, as recorded in
//! `tests/fixtures/x86_processors/{clang,gcc}.list` by
//! `scripts/measure_x86_processors.py`, and the feature macros of what bcc
//! has no intrinsics for stay undefined. Also each compiler's refusals,
//! warnings and notes, and `-mcpu=` for WebAssembly.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        collections::BTreeSet,
        process::{
            Command,
            Output,
        },
    };

    fn bcc(flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(flags)
            .args(["-E", "-dM", "--input", ""])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap()
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    /// The macros `output` defines, by name.
    fn defined(output: &Output) -> BTreeSet<String> {
        text(&output.stdout)
            .lines()
            .filter_map(|line| line.strip_prefix("#define "))
            .filter_map(|line| line.split(' ').next())
            .map(str::to_owned)
            .collect()
    }

    /// Whether `name` is spelled as a processor macro (`__haswell__`), and
    /// is not one of bcc's own (`__bcc__`).
    fn processor_macro(name: &str) -> bool {
        !name.starts_with("__bcc")
            && name.strip_prefix("__").is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_ascii_lowercase())
                    && rest
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            })
    }

    /// Compares bcc with one compiler's fixture under its identity.
    fn compare(fixture: &str, identity: &str) {
        let mut scope = BTreeSet::new();
        let mut always = BTreeSet::new();
        let mut checked = 0;
        for line in fixture.lines().filter(|line| !line.starts_with('#')) {
            let mut words = line.split(' ');
            match words.next() {
                | Some("scope") => scope.extend(words.map(str::to_owned)),
                | Some("always") => always.extend(words.map(str::to_owned)),
                | Some(option @ ("march" | "mtune")) => {
                    let name = words.next().unwrap();
                    let rest: Vec<&str> = words.collect();
                    let split = rest.iter().position(|&word| word == "|").unwrap();
                    let expected: BTreeSet<String> =
                        rest[..split].iter().map(|&word| word.to_owned()).collect();
                    let left: Vec<&str> = rest[split + 1..]
                        .iter()
                        .copied()
                        .filter(|word| !word.is_empty())
                        .collect();
                    let flag = format!("-{option}={name}");
                    let output = bcc(&[
                        "--target=x86_64-unknown-linux-gnu",
                        &format!("--compiler-identity={identity}"),
                        &flag,
                    ]);
                    assert!(output.status.success(), "{flag}: {}", text(&output.stderr));
                    let found = defined(&output);
                    let mut actual: BTreeSet<String> = found
                        .iter()
                        .filter(|name| {
                            scope.contains(*name)
                                || (processor_macro(name) && !always.contains(*name))
                        })
                        .cloned()
                        .collect();
                    // bcc has no tuning model and leaves out Clang's
                    // default `__tune_k8__` (`macro-exclusions.tsv`); a
                    // `-march=` that names it defines it.
                    let mut expected = expected;
                    if identity == "clang" && option == "mtune" {
                        _ = expected.remove("__tune_k8__");
                        _ = actual.remove("__tune_k8__");
                    }
                    assert_eq!(actual, expected, "{identity} {flag}");
                    for name in left {
                        assert!(!found.contains(name), "{identity} {flag} defines {name}");
                    }
                    checked += 1;
                },
                | _ => {},
            }
        }
        assert!(checked > 100, "{identity}: only {checked} options");
    }

    #[test]
    fn processor_macros_equal_clangs() {
        compare(
            include_str!("../fixtures/x86_processors/clang.list"),
            "clang",
        );
    }

    #[test]
    fn processor_macros_equal_gccs() {
        compare(include_str!("../fixtures/x86_processors/gcc.list"), "gcc");
    }

    /// Each compiler's words for a processor it does not take, with the
    /// note that lists the valid ones, its warnings, and Clang's refusal
    /// of `-mcpu=` for x86, which GCC takes as a deprecated `-mtune=`.
    #[test]
    fn refused_processors_are_each_compilers_errors() {
        let linux = "--target=x86_64-unknown-linux-gnu";
        let cases: [(&[&str], i32, &[&str]); 9] = [
            (
                &["-march=bogus"],
                1,
                &[
                    "error: unknown target CPU 'bogus'",
                    "note: valid target CPU values are: nocona, core2,",
                ],
            ),
            (
                &["-mtune=bogus"],
                1,
                &[
                    "error: unknown target CPU 'bogus'",
                    "note: valid target CPU values are: i386, i486,",
                ],
            ),
            (
                &["-mcpu=haswell"],
                1,
                &["error: unsupported option '-mcpu=' for target 'x86_64-unknown-linux-gnu'"],
            ),
            (
                &["--compiler-identity=gcc", "-march=bogus"],
                1,
                &[
                    "error: bad value 'bogus' for '-march=' switch",
                    "note: valid arguments to '-march=' switch are: nocona core2",
                ],
            ),
            (
                &["--compiler-identity=gcc", "-march=generic"],
                1,
                &["error: 'generic' CPU can be used only for '-mtune=' switch"],
            ),
            (
                &["--compiler-identity=gcc", "-march=i686"],
                1,
                &["error: CPU you selected does not support x86-64 instruction set"],
            ),
            (
                &["--compiler-identity=gcc", "-mcpu=haswell"],
                0,
                &["warning: '-mcpu=' is deprecated; use '-mtune=' or '-march=' instead"],
            ),
            (
                &["--compiler-identity=gcc", "-march=knl"],
                0,
                &["warning: '-march=knl' support will be removed in GCC 15 [-Wdeprecated]"],
            ),
            (
                &["--target=wasm32-unknown-unknown", "-mcpu=bogus"],
                1,
                &[
                    "error: unknown target CPU 'bogus'",
                    "note: valid target CPU values are: mvp, bleeding-edge, generic, lime1",
                ],
            ),
        ];
        for (flags, status, messages) in cases {
            let flags = if flags[0].starts_with("--target") {
                flags.to_vec()
            } else {
                [&[linux][..], flags].concat()
            };
            let output = bcc(&flags);
            assert_eq!(
                output.status.code(),
                Some(status),
                "{flags:?}: {}",
                text(&output.stderr)
            );
            for message in messages {
                assert!(
                    text(&output.stderr).contains(message),
                    "{flags:?}: {}",
                    text(&output.stderr)
                );
            }
        }
        // GCC takes `-mcpu=` as `-mtune=`.
        let output = bcc(&[linux, "--compiler-identity=gcc", "-mcpu=haswell"]);
        assert!(defined(&output).contains("__tune_haswell__"));
    }

    /// A later option outranks an earlier one, in both orders: `-mno-avx2`
    /// after or before `-march=haswell` takes AVX2 away, and a later
    /// `-march=` replaces an earlier one's processor and features.
    #[test]
    fn processor_options_follow_their_order() {
        let linux = "--target=x86_64-unknown-linux-gnu";
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for flags in [
                &["-march=haswell", "-mno-avx2"][..],
                &["-mno-avx2", "-march=haswell"],
            ] {
                let found = defined(&bcc(&[&[linux, identity][..], flags].concat()));
                assert!(!found.contains("__AVX2__"), "{identity} {flags:?}");
                assert!(found.contains("__AVX__"), "{identity} {flags:?}");
            }
            let found = defined(&bcc(&[
                linux,
                identity,
                "-march=skylake-avx512",
                "-march=core2",
            ]));
            assert!(
                !found.contains("__AVX__") && found.contains("__SSSE3__"),
                "{identity}"
            );
            assert!(!found.contains("__skylake_avx512__"), "{identity}");
        }
    }

    /// wasm32's `-mcpu=`: Clang's processors, each with the macros of the
    /// features bcc's code has; `mvp`, whose code bcc does not generate, is
    /// refused by name; `bleeding-edge` brings tail calls.
    #[test]
    fn webassembly_processors() {
        let wasm = "--target=wasm32-unknown-unknown";
        let generic = defined(&bcc(&[wasm]));
        assert_eq!(defined(&bcc(&[wasm, "-mcpu=generic"])), generic);
        let lime1 = defined(&bcc(&[wasm, "-mcpu=lime1"]));
        assert!(
            !lime1.contains("__wasm_bulk_memory__") && !lime1.contains("__wasm_reference_types__")
        );
        assert!(lime1.contains("__wasm_sign_ext__"));
        let edge = defined(&bcc(&[wasm, "-mcpu=bleeding-edge"]));
        assert!(edge.contains("__wasm_tail_call__") && !edge.contains("__wasm_simd128__"));
        let output = bcc(&[wasm, "-mcpu=mvp"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains("'-mcpu=mvp' is not supported"),
            "{}",
            text(&output.stderr)
        );
    }
}
