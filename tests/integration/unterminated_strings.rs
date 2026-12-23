//! Clang's `-Wunterminated-string-initialization`: a string literal that
//! fills a character array but for its null character, under `-Wextra`,
//! with its place, words and controls; GCC 14 has no such warning in C.
//! Each expected answer is Clang 23's.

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

    const WORDS: &str = "initializer-string for character array is too long, array size is 3 but \
                         initializer has size 4 (including the null terminating character); did \
                         you mean to use the 'nonstring' attribute? \
                         [-Wunterminated-string-initialization]";

    /// Which declarations Clang warns of, and where: character arrays of
    /// each kind, wide and UTF literals, braces, members and designators,
    /// nested arrays, but not a literal whose last kept element is a null
    /// character, nor one that fits.
    #[test]
    fn clang_warns_where_the_null_character_is_dropped() {
        let source = "typedef __WCHAR_TYPE__ wchar_t;\nchar a1[3] = \"abc\";\nchar a2[3] = \
                      {\"abc\"};\nunsigned char a3[3] = \"abc\";\nwchar_t w1[3] = \
                      L\"abc\";\nstruct S { char m[3]; int x; } s1 = { \"abc\", 1 };\nstruct S s2 \
                      = { .m = \"abc\" };\nchar n1[2][3] = { \"abc\", \"de\" };\nchar ok1[4] = \
                      \"abc\";\nchar ok2[3] = \"ab\\0\";\nchar ok3[] = \"abc\";\nvoid f(void) { \
                      char l[3] = \"abc\"; (void)l; }\nchar e0[0] = \"\";\n";
        let output = bcc(&["-Wextra", "--input", source]);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        let places: Vec<&str> = stderr
            .lines()
            .filter(|line| line.contains("[-Wunterminated-string-initialization]"))
            .map(|line| line.split(": warning").next().unwrap())
            .collect();
        assert_eq!(
            places,
            [
                "<input>:2:14",
                "<input>:3:15",
                "<input>:4:23",
                "<input>:5:17",
                "<input>:6:39",
                "<input>:7:22",
                "<input>:8:19",
                "<input>:12:28",
                "<input>:13:14",
            ],
            "{stderr}"
        );
        assert!(
            stderr.contains(&format!("<input>:2:14: warning: {WORDS}")),
            "{stderr}"
        );
    }

    /// The group is in `-Wextra` only; its own option, `-Wno-`, `-Werror=`,
    /// `#pragma clang diagnostic` and a system header control it, as in
    /// Clang. `nonstring` on the object silences it, but not a macro that
    /// spells the attribute, as glibc's `<sys/cdefs.h>` defines one; on a
    /// member it silences it for that member. GCC 14's identity gives none.
    #[test]
    fn the_warning_has_clangs_controls() {
        let plain = "char a[3] = \"abc\";\n";
        for (source, args, identity, expected) in [
            (plain, &[][..], "clang", None),
            (plain, &["-Wall"], "clang", None),
            (plain, &["-Wextra"], "clang", Some(false)),
            (
                plain,
                &["-Wunterminated-string-initialization"],
                "clang",
                Some(false),
            ),
            (
                plain,
                &["-Wextra", "-Wno-unterminated-string-initialization"],
                "clang",
                None,
            ),
            (
                plain,
                &["-Wextra", "-Werror=unterminated-string-initialization"],
                "clang",
                Some(true),
            ),
            (
                plain,
                &["-Werror=unterminated-string-initialization"],
                "clang",
                Some(true),
            ),
            (plain, &["-Wextra", "-Werror"], "clang", Some(true)),
            (
                "#pragma clang diagnostic ignored \"-Wunterminated-string-initialization\"\nchar \
                 a[3] = \"abc\";\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            (
                "#pragma clang diagnostic warning \"-Wunterminated-string-initialization\"\nchar \
                 a[3] = \"abc\";\n",
                &[],
                "clang",
                Some(false),
            ),
            (
                "# 1 \"h.h\" 1 3\nchar a[3] = \"abc\";\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            (
                "char a[3] __attribute__((nonstring)) = \"abc\";\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            (
                "extern char a[3] __attribute__((__nonstring__));\nchar a[3] = \"abc\";\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            (
                "#define __attribute_nonstring__ __attribute__((__nonstring__))\nchar a[3] = \
                 \"abc\";\n",
                &["-Wextra"],
                "clang",
                Some(false),
            ),
            (
                "__attribute__((nonstring)) char a[3] = \"abc\";\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            (
                "struct T { __attribute__((nonstring)) char m[3]; } t = { \"abc\" };\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            // A member's `nonstring` reaches no other record.
            (
                "struct T { char m[3] __attribute__((nonstring)); };\nstruct U { char m[3]; } u = \
                 { \"abc\" };\n",
                &["-Wextra"],
                "clang",
                Some(false),
            ),
            (
                "struct T { char m[3] __attribute__((nonstring)); };\nstruct V { struct T t; } v \
                 = { { \"abc\" } };\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            (
                "struct T { char m[3] __attribute__((nonstring)); } t = { \"abc\" };\n",
                &["-Wextra"],
                "clang",
                None,
            ),
            (plain, &["-Wextra"], "gcc", None),
        ] {
            let flag = format!("--compiler-identity={identity}");
            let mut all = vec![flag.as_str()];
            all.extend_from_slice(args);
            all.extend(["--input", source]);
            let output = bcc(&all);
            let stderr = text(&output.stderr);
            let warned = stderr.contains("-Wunterminated-string-initialization]");
            assert_eq!(
                warned,
                expected.is_some(),
                "{identity} {args:?}: {source}\n{stderr}"
            );
            let error = expected == Some(true);
            assert_eq!(
                output.status.code(),
                Some(i32::from(error)),
                "{identity} {args:?}: {source}\n{stderr}"
            );
        }
    }

    /// `nonstring` silences the warning for the member or object it is
    /// written on, wherever that member stands (nested records, arrays of
    /// records, designators), and not for its neighbours; a standard
    /// attribute after a type specifier or an array declarator appertains to
    /// the type, which Clang refuses or ignores, and warns on; a declaration
    /// of no character array type gets Clang's `-Wignored-attributes`
    /// warning. Each place is Clang 23's.
    #[test]
    fn nonstring_silences_only_its_own_declaration() {
        let source = "char a1[4] = \"abcd\";\n[[gnu::nonstring]] char a2[4] = \"abcd\";\nchar \
                      [[gnu::nonstring]] a3[4] = \"abcd\";\nchar a4 [[gnu::nonstring]] [4] = \
                      \"abcd\";\nchar a5[4] [[gnu::nonstring]] = \"abcd\";\nstruct S { char \
                      m1[4]; __attribute__((nonstring)) char m2[4], m3[4]; char m4[4] \
                      __attribute__((nonstring)), m5[4]; };\nstruct S v = { \"abcd\", \"abcd\", \
                      \"abcd\", \"abcd\", \"abcd\" };\nstruct O { struct S s; char t[4]; } o[2] = \
                      { [1].s.m2 = \"abcd\", [1].s.m1 = \"abcd\", [0].t = \"abcd\" };\nstruct { \
                      int i __attribute__((nonstring)); } w;\n";
        let output = bcc(&["-std=c23", "-Wextra", "--input", source]);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        let places: Vec<String> = stderr
            .lines()
            .filter(|line| line.starts_with("<input>:"))
            .map(|line| {
                let (place, rest) = line.split_once(": ").unwrap();
                let kind = if rest.contains("[-Wunterminated-string-initialization]") {
                    "unterminated"
                } else if rest.contains("cannot be applied to types") {
                    "type error"
                } else if rest.contains("cannot be applied to a type [-Wignored-attributes]") {
                    "type ignored"
                } else if rest.contains("character array type; type is 'int'") {
                    "not an array"
                } else {
                    rest
                };
                format!("{place} {kind}")
            })
            .collect();
        assert_eq!(
            places,
            [
                "<input>:1:14 unterminated",
                "<input>:3:8 type error",
                "<input>:3:33 unterminated",
                "<input>:5:14 type ignored",
                "<input>:5:33 unterminated",
                "<input>:7:16 unterminated",
                "<input>:7:48 unterminated",
                "<input>:8:76 unterminated",
                "<input>:8:92 unterminated",
                "<input>:9:10 not an array",
            ],
            "{stderr}"
        );
    }

    /// Clang's `-Wc++-unterminated-string-initialization`, in `-Weverything`
    /// alone of the groups bcc models, warns of every array a string fills
    /// to the last element, whatever `nonstring` or the last character says,
    /// after the C warning at the same place.
    #[test]
    fn the_cxx_compatibility_warning_ignores_nonstring() {
        let source = "char a[3] = \"abc\";\nchar b[3] = \"ab\\0\";\nchar c[3] \
                      __attribute__((nonstring)) = \"abc\";\nchar d[4] = \"abc\";\n";
        let output = bcc(&[
            "-Wc++-unterminated-string-initialization",
            "-Wextra",
            "--input",
            source,
        ]);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        let wanted = [
            ("<input>:1:13", "-Wunterminated-string-initialization]"),
            ("<input>:1:13", "-Wc++-unterminated-string-initialization]"),
            ("<input>:2:13", "-Wc++-unterminated-string-initialization]"),
            ("<input>:3:40", "-Wc++-unterminated-string-initialization]"),
        ];
        let lines: Vec<&str> = stderr
            .lines()
            .filter(|line| line.starts_with("<input>:"))
            .collect();
        assert_eq!(lines.len(), wanted.len(), "{stderr}");
        for (line, (place, group)) in lines.iter().zip(wanted) {
            assert!(
                line.starts_with(&format!("{place}: warning")),
                "{line}\n{stderr}"
            );
            assert!(line.ends_with(group), "{line}\n{stderr}");
        }
        let plain = bcc(&["-Wextra", "--input", source]);
        assert!(
            !text(&plain.stderr).contains("c++"),
            "{}",
            text(&plain.stderr)
        );
    }

    /// Standard attribute lists where Clang 23 takes them: a leading
    /// sequence of any length belongs to the declaration, however written
    /// or expanded; after the last declaration specifier, a `*`, an array
    /// or a function declarator, a list belongs to the type, where Clang
    /// rejects an attribute of the declaration (a `gnu::` one after a
    /// declarator only with a warning) and applies it to nothing; between
    /// two specifiers, after a pointer's qualifiers or after a file-scope
    /// `__extension__` Clang takes none. Each answer is Clang 23's, from the
    /// generated differential of the pull request that made it.
    #[test]
    fn attribute_lists_take_clangs_positions() {
        for (source, status, kinds) in [
            (
                "[[deprecated]] [[gnu::nonstring]] char a[3] = \"abc\";",
                0,
                &[][..],
            ),
            (
                "[[vendor::x]] [[gnu::nonstring, deprecated]] [[clang::annotate(\"x\")]] char \
                 a[3] = \"abc\";",
                0,
                &["unknown attribute"][..],
            ),
            (
                "char [[deprecated]] a[3] = \"ab\";",
                1,
                &["'deprecated' attribute cannot be applied to types"][..],
            ),
            (
                "char [[vendor::x]] [[gnu::nonstring]] a[3] = \"abc\";",
                1,
                &[
                    "'gnu::nonstring' attribute cannot be applied to types",
                    "unknown attribute",
                    "initializer-string",
                ][..],
            ),
            (
                "#define NS [[gnu::nonstring]]\nchar NS a[3] = \"abc\";",
                1,
                &[
                    "'gnu::nonstring' attribute cannot be applied to types",
                    "initializer-string",
                ][..],
            ),
            (
                "const [[deprecated]] char a[3] = \"ab\";",
                1,
                &["an attribute list cannot appear here"][..],
            ),
            (
                "char a[3] [[gnu::aligned(4)]] = \"ab\";",
                1,
                &["attribute 'gnu::aligned' ignored, because it cannot be applied to a type"][..],
            ),
            (
                "char * [[deprecated]] p;",
                1,
                &["'deprecated' attribute cannot be applied to types"][..],
            ),
            (
                "char * const [[deprecated]] p;",
                1,
                &["an attribute list cannot appear here"][..],
            ),
            (
                "__extension__ [[gnu::nonstring]] char a[3] = \"abc\";",
                1,
                &["an attribute list cannot appear here", "initializer-string"][..],
            ),
            (
                "struct S { __extension__ [[gnu::nonstring]] char a[3]; } s = { \"abc\" };",
                0,
                &[][..],
            ),
            (
                "struct S { [[deprecated]] __extension__ char a[3]; };",
                1,
                &["an attribute list cannot appear here"][..],
            ),
            (
                "struct S { char [[gnu::nonstring]] a[3]; } s = { \"abc\" };",
                1,
                &[
                    "'gnu::nonstring' attribute cannot be applied to types",
                    "initializer-string",
                ][..],
            ),
            ("char a __attribute__((unused)) [3];", 1, &["expected"][..]),
            // An alignment specifier, a GNU attribute or a calling
            // convention after the list leaves it for the type.
            ("int [[]] _Alignas(8) a1;", 0, &[][..]),
            ("int [[]] alignas(8) a2;", 0, &[][..]),
            (
                "int [[vendor::tag]] _Alignas(16) a4;",
                0,
                &["unknown attribute"][..],
            ),
            (
                "int [[deprecated]] _Alignas(8) a5;",
                1,
                &["'deprecated' attribute cannot be applied to types"][..],
            ),
            (
                "int [[]] _Alignas(8) const a6;",
                1,
                &["an attribute list cannot appear here"][..],
            ),
            (
                "typedef int T;\nconst [[deprecated]] T a7;",
                1,
                &["'deprecated' attribute cannot be applied to types"][..],
            ),
        ] {
            let output = bcc(&[
                "-std=c23",
                "-Werror=unterminated-string-initialization",
                "-Werror=ignored-attributes",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert_eq!(output.status.code(), Some(status), "{source}\n{stderr}");
            let diagnostics = stderr
                .lines()
                .filter(|line| line.contains(": error: ") || line.contains(": warning: "))
                .count();
            assert_eq!(diagnostics, kinds.len(), "{source}\n{stderr}");
            for kind in kinds {
                assert!(stderr.contains(kind), "{source}: {kind}\n{stderr}");
            }
        }
    }

    /// A `nonstring` Clang rejects or ignores silences nothing: with an
    /// argument, on a typedef or a function, or in an unknown namespace;
    /// on a member that is no character array it is ignored with Clang's
    /// warning wherever it is written.
    #[test]
    fn a_rejected_nonstring_silences_nothing() {
        for (source, kinds) in [
            (
                "__attribute__((nonstring(1))) char a[3] = \"abc\";",
                &[
                    "'nonstring' attribute takes no arguments",
                    "initializer-string",
                ][..],
            ),
            (
                "typedef char t[3] __attribute__((nonstring));\nt a = \"abc\";",
                &[
                    "'nonstring' attribute only applies to variables and non-static data members",
                    "initializer-string",
                ][..],
            ),
            (
                "__attribute__((nonstring)) int f(void);",
                &["'nonstring' attribute only applies to variables and non-static data members"][..],
            ),
            (
                "struct S { [[vendor::nonstring]] char a[3]; } s = { \"abc\" };",
                &["unknown attribute", "initializer-string"][..],
            ),
            (
                "struct S { __attribute__((nonstring)) int value; };",
                &["character array type; type is 'int'"][..],
            ),
        ] {
            let output = bcc(&[
                "-std=c23",
                "-Werror=unterminated-string-initialization",
                "-Werror=ignored-attributes",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{source}\n{stderr}");
            let diagnostics = stderr
                .lines()
                .filter(|line| line.contains(": error: ") || line.contains(": warning: "))
                .count();
            assert_eq!(diagnostics, kinds.len(), "{source}\n{stderr}");
            for kind in kinds {
                assert!(stderr.contains(kind), "{source}: {kind}\n{stderr}");
            }
        }
    }

    /// Clang's `-Wc++-compat` holds the C++ warning, so `-Werror=c++-compat`
    /// fails the unit, as in Clang 23.
    #[test]
    fn cxx_compat_holds_the_cxx_warning() {
        let source = "char buffer[3] __attribute__((nonstring)) = \"abc\";\n";
        let output = bcc(&["-Werror=c++-compat", "--input", source]);
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(
            stderr.contains("[-Werror,-Wc++-unterminated-string-initialization]"),
            "{stderr}"
        );
        let output = bcc(&["-Wc++-compat", "-Wno-c++-compat", "--input", source]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert!(text(&output.stderr).is_empty(), "{}", text(&output.stderr));
    }

    /// Every attribute bcc's catalog knows, with and without a valid
    /// argument list, written where a standard list appertains to a type
    /// (after the specifiers, a `*`, an array or a function declarator, and
    /// beside a calling convention), as `scripts/attribute_type_positions.py`
    /// recorded Clang 23's and GCC 14's verdicts on it: under each
    /// identity, bcc rejects no line its compiler accepts, but the
    /// `ACCEPTED_GAPS` lines. The fixture gives each position's declaration
    /// and options.
    #[test]
    fn no_attribute_in_a_type_position_is_rejected_where_its_compiler_accepts_it() {
        let fixture = include_str!("../fixtures/semantic/attribute-type-positions.list");
        let mut prelude = "";
        let mut positions = Vec::new();
        let mut rows: Vec<Vec<&str>> = Vec::new();
        for line in fixture.lines().filter(|line| !line.starts_with('#')) {
            if let Some(text) = line.strip_prefix("@prelude|") {
                prelude = text;
            } else if let Some(position) = line.strip_prefix("@position|") {
                positions.push(position.splitn(3, '|').collect::<Vec<_>>());
            } else {
                rows.push(line.split('|').collect());
            }
        }
        assert_eq!(positions.len(), 7, "{positions:?}");
        let mut rejected = Vec::new();
        for position in &positions {
            let &[name, template, options] = position.as_slice() else {
                panic!("{position:?}")
            };
            let lines: Vec<&Vec<&str>> = rows.iter().filter(|row| row[0] == name).collect();
            let mut source = format!("{prelude}\n");
            for (index, row) in lines.iter().enumerate() {
                source += &template
                    .replace("{attribute}", row[1])
                    .replace("{index}", &index.to_string());
                source.push('\n');
            }
            for (column, identity) in [(2, "clang"), (3, "gcc")] {
                let identity = format!("--compiler-identity={identity}");
                let mut args = vec![identity.as_str(), "-std=c23", "-ferror-limit=0"];
                args.extend(options.split_whitespace());
                args.push("-");
                // A unit is too long for a Windows command line (32,767
                // characters), so it goes through standard input.
                let output = bcc_stdin(&args, &source);
                let stderr = text(&output.stderr);
                for line in stderr.lines() {
                    let Some(rest) = line.strip_prefix("<stdin>:") else {
                        continue;
                    };
                    let mut fields = rest.splitn(3, ':');
                    let number: usize = fields.next().unwrap().parse().unwrap();
                    if !fields.nth(1).unwrap_or_default().starts_with(" error") {
                        continue;
                    }
                    // The prelude is the first line.
                    let row = lines[number - 2];
                    if row[column] != "error"
                        && !ACCEPTED_GAPS.contains(&(name, row[1]))
                        && !rejected.contains(&(name, row[1], identity.clone()))
                    {
                        rejected.push((name, row[1], identity.clone()));
                    }
                }
            }
        }
        assert!(rejected.is_empty(), "{rejected:?}");
    }

    /// Lines of the type-position fixture bcc rejects although the
    /// compiler it follows accepts them, as `main` did: Clang ignores an
    /// argumentless `gnu::vector_size` after the specifiers with a warning,
    /// which bcc rejects as invalid; GCC ignores a declaration attribute in
    /// a type position with a warning (`alias`, `error`, `warning`), which
    /// GCC's identity applies to the declaration and checks there; and GCC
    /// warns of `nonnull` naming a parameter a function lacks and knows no
    /// `selectany` off Windows, both of which bcc rejects.
    const ACCEPTED_GAPS: [(&str, &str); 13] = [
        ("specifier", "gnu::vector_size"),
        ("cconv-specifier", "gnu::vector_size"),
        ("specifier", "gnu::alias(\"t\")"),
        ("specifier", "gnu::error(\"x\")"),
        ("specifier", "gnu::warning(\"x\")"),
        ("pointer", "gnu::alias(\"t\")"),
        ("pointer", "gnu::error(\"x\")"),
        ("pointer", "gnu::warning(\"x\")"),
        ("array", "gnu::alias(\"t\")"),
        ("array", "gnu::error(\"x\")"),
        ("array", "gnu::warning(\"x\")"),
        ("function", "gnu::nonnull(1)"),
        ("function", "gnu::selectany"),
    ];

    fn bcc(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-unknown-linux-gnu",
                "-ffreestanding",
                "-fsyntax-only",
                "--diagnostic-format=clang",
            ])
            .args(args)
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap()
    }

    /// [`bcc`] with `input` on standard input.
    fn bcc_stdin(args: &[&str], input: &str) -> Output {
        use std::io::Write as _;
        let mut child = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-unknown-linux-gnu",
                "-ffreestanding",
                "-fsyntax-only",
                "--diagnostic-format=clang",
            ])
            .args(args)
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        // The child reads the whole unit before it writes a diagnostic.
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }
}
