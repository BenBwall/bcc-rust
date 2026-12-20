//! Clang's `-Wunterminated-string-initialization`: a string literal that
//! fills a character array but for its null character, under `-Wextra`,
//! with its place, words and controls; GCC 14 has no such warning in C.
//! Each expected answer is Clang 23's.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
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
    /// member it silences it for the unit's structures. GCC 14's identity
    /// gives none.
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

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }
}
