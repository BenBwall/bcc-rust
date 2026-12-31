//! `-march=` and `-mtune=` with every processor the pinned Clang and GCC
//! 14.2 take: bcc's predefined processor macros and the macros of the
//! features it implements equal the reference compiler's, as recorded in
//! `tests/fixtures/x86_processors/{clang,gcc}.list` by
//! `scripts/measure_x86_processors.py`, and the feature macros of what bcc
//! has no intrinsics for, the recorded gaps of `macro-gaps.list`, stay
//! undefined. Also each compiler's refusals,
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

    /// Compares bcc with one compiler's fixture under its identity: every
    /// feature macro equal, but the recorded gaps
    /// (`tests/fixtures/x86_processors/macro-gaps.list`), which bcc leaves
    /// undefined.
    fn compare(fixture: &str, identity: &str) {
        let list = include_str!("../fixtures/x86_processors/macro-gaps.list");
        let gaps: BTreeSet<&str> = list
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| line.strip_prefix("option ").unwrap_or(line))
            .filter_map(|line| line.split(' ').next())
            .collect();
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
                    let mut expected: BTreeSet<String> =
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
                    if identity == "clang" && option == "mtune" {
                        _ = expected.remove("__tune_k8__");
                        _ = actual.remove("__tune_k8__");
                    }
                    assert_eq!(actual, expected, "{identity} {flag}");
                    for name in left {
                        assert!(gaps.contains(name), "{identity} {flag}: {name} is no gap");
                        assert!(!found.contains(name), "{identity} {flag} defines {name}");
                    }
                    checked += 1;
                },
                | _ => {},
            }
        }
        assert!(checked > 100, "{identity}: only {checked} options");
        // A gap no processor brings: bcc refuses the options the reference
        // defines it with, or leaves it undefined with them.
        for line in list.lines().filter_map(|line| line.strip_prefix("option ")) {
            let (gap, _) = line.split_once(": ").unwrap();
            let mut words = gap.split(' ');
            let name = words.next().unwrap();
            if words.next() != Some(identity) {
                continue;
            }
            let options: Vec<&str> = words.collect();
            let output = bcc(&[
                &["--target=x86_64-unknown-linux-gnu"],
                &[&*format!("--compiler-identity={identity}")],
                &options[..],
            ]
            .concat());
            assert!(
                !output.status.success() || !defined(&output).contains(name),
                "{identity} {options:?} defines {name}"
            );
        }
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
        let cases: [(&[&str], i32, &[&str]); 14] = [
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
            // GCC's driver warns of `-mcpu=`, and `cc1` refuses it as the
            // `-mtune=` it reads it as.
            (
                &["--compiler-identity=gcc", "-mcpu=foo"],
                1,
                &[
                    "warning: '-mcpu=' is deprecated; use '-mtune=' or '-march=' instead",
                    "error: bad value 'foo' for '-mtune=' switch",
                    "note: valid arguments to '-mtune=' switch are: nocona core2",
                ],
            ),
            // No name: GCC's driver refuses it; Clang takes `-march=` alone
            // (below) and refuses `-mcpu=` for x86 after a warning.
            (
                &["--compiler-identity=gcc", "-march="],
                1,
                &["error: missing argument to '-march='"],
            ),
            (
                &["--compiler-identity=gcc", "-mtune="],
                1,
                &["error: missing argument to '-mtune='"],
            ),
            (
                &["--compiler-identity=gcc", "-mcpu="],
                1,
                &[
                    "warning: '-mcpu=' is deprecated; use '-mtune=' or '-march=' instead",
                    "error: missing argument to '-mcpu='",
                ],
            ),
            (
                &["-mcpu="],
                1,
                &[
                    "warning: joined argument expects additional value: '-mcpu=' \
                     [-Wunused-command-line-argument]",
                    "error: unsupported option '-mcpu=' for target",
                ],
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
        // A `-mcpu=` GCC takes is no error: the warning comes from its
        // driver, without `cc1`'s prefix.
        assert!(output.status.success());
        assert!(
            !text(&output.stderr).contains("cc1:"),
            "{}",
            text(&output.stderr)
        );
        // GCC's driver warns of `-mcpu=` before `cc1` reports anything, and
        // `cc1` checks the last `-march=` before the last `-mtune=`.
        let output = bcc(&[
            linux,
            "--compiler-identity=gcc",
            "-mtune=foo",
            "-march=bar",
            "-mcpu=baz",
        ]);
        let lines: Vec<String> = text(&output.stderr)
            .lines()
            .filter(|line| !line.contains("note:"))
            .map(str::to_owned)
            .collect();
        assert!(lines.len() == 3, "{lines:?}");
        assert!(
            lines[0].contains("warning: '-mcpu=' is deprecated"),
            "{lines:?}"
        );
        assert!(
            lines[1].contains("error: bad value 'bar' for '-march='"),
            "{lines:?}"
        );
        assert!(
            lines[2].contains("error: bad value 'baz' for '-mtune='"),
            "{lines:?}"
        );
        // Clang's `-march=` without a name leaves the target without
        // processor macros, as with no processor at all.
        let output = bcc(&[linux, "-march="]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let found = defined(&output);
        assert!(
            !found.contains("__k8")
                && !found.contains("__k8__")
                && !found.contains("__FXSR__")
                && found.contains("__SSE2__")
        );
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
        // What `-mno-` takes from a processor: under GCC CRC32 with SSE4.2
        // and below, which its processors have only by default, while
        // POPCNT, their own, stays; under Clang CRC32 is the processor's own.
        // `-mno-avx512f` takes EVEX512 from GCC's `knl` and `knm` alone.
        for flags in [
            &["-march=haswell", "-mno-sse4.2"][..],
            &["-mno-sse4.1", "-march=znver4"],
            &["-march=x86-64-v3", "-mno-sse4.2"],
        ] {
            let gcc = defined(&bcc(
                &[&[linux, "--compiler-identity=gcc"][..], flags].concat()
            ));
            assert!(
                !gcc.contains("__CRC32__") && gcc.contains("__POPCNT__"),
                "{flags:?}"
            );
        }
        let clang = defined(&bcc(&[linux, "-march=haswell", "-mno-sse4.2"]));
        assert!(clang.contains("__CRC32__"));
        for (flags, evex512) in [
            (&["-march=knl", "-mno-avx512f"][..], false),
            (&["-march=knm", "-mno-avx"], false),
            (&["-march=knl"], true),
            (&["-march=skylake-avx512", "-mno-avx512f"], true),
        ] {
            let found = defined(&bcc(
                &[&[linux, "--compiler-identity=gcc"][..], flags].concat()
            ));
            assert_eq!(found.contains("__EVEX512__"), evex512, "{flags:?}");
        }
    }

    /// The feature Clang names when it refuses to inline an `always_inline`
    /// function into one without its features: the first the caller lacks
    /// of those the callee's attribute names, as it names them, then of its
    /// `arch=` processor's in Clang's order, measured by
    /// `scripts/measure_x86_processors.py`.
    #[test]
    fn refused_inlining_names_clangs_first_feature() {
        for (callee, caller, feature) in [
            ("arch=skylake-avx512", "arch=haswell", "avx512cd"),
            ("arch=haswell", "", "movbe"),
            ("arch=icelake-server", "", "gfni"),
            ("bmi,avx2", "", "bmi"),
            ("avx2,bmi", "", "avx2"),
        ] {
            let caller = if caller.is_empty() {
                String::new()
            } else {
                format!("__attribute__((target(\"{caller}\"))) ")
            };
            let source = format!(
                "static inline __attribute__((always_inline, target(\"{callee}\"))) int h(int x) \
                 {{ return x; }}\n{caller}int f(int x) {{ return h(x); }}\n"
            );
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(["--target=x86_64-unknown-linux-gnu", "-S", "-o", "-"])
                .args(["--input", &source])
                .env("NO_COLOR", "1")
                .output()
                .unwrap();
            assert!(
                text(&output.stderr).contains(&format!(
                    "requires target feature '{feature}', but would be inlined into function 'f' \
                     that is compiled without support for '{feature}'"
                )),
                "{callee}: {}",
                text(&output.stderr)
            );
        }
    }

    /// Review 5 of #577: under GCC's identity a `target` or pragma region's
    /// `no-sse4` reads as on main. `no-sse4,no-evex512` under `-mavx512f`
    /// compiles, and a later `no-sse4.2` region gives no `popcnt`, where
    /// GCC 14 calls `__popcountdi2`.
    #[test]
    fn no_sse4_regions_compile_as_on_main() {
        let run = |args: &[&str], source: &str| {
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    "--compiler-identity=gcc",
                    "-O2",
                    "-S",
                ])
                .args(args)
                .args(["-o", "-", "--input", source])
                .env("NO_COLOR", "1")
                .output()
                .unwrap()
        };
        for source in [
            "__attribute__((target(\"no-sse4,no-evex512\"))) int f(int x) { return x + 1; }\n",
            "#pragma GCC target(\"no-sse4,no-evex512\")\nint f(int x) { return x + 1; }\n",
        ] {
            let output = run(&["-mavx512f"], source);
            assert!(
                output.status.success(),
                "{source}: {}",
                text(&output.stderr)
            );
        }
        let output = run(
            &[],
            "#pragma GCC target(\"arch=k8,no-sse4\")\n#pragma GCC target(\"no-sse4.2\")\nunsigned \
             f(unsigned x) { return __builtin_popcount(x); }\n",
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            !text(&output.stdout).contains("popcnt"),
            "{}",
            text(&output.stdout)
        );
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
