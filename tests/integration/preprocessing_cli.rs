//! Startup definitions, undefinitions and forced includes through the CLI.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own command inputs and captured output."
)]

#[cfg(test)]
mod tests {
    use std::{
        io::Write as _,
        process::{
            Command,
            Output,
            Stdio,
        },
    };

    fn bcc(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(args)
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap()
    }

    fn text(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    fn clean(output: &Output) {
        let text = text(output);
        assert!(
            output.status.success() && !text.contains("error:") && !text.contains("warning:"),
            "{text}"
        );
    }

    /// `-E -P` under each compiler personality, for `source`.
    fn preprocessed(personality: &str, source: &str) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([personality, "-std=gnu23", "-E", "-P", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", text(&output));
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
    }

    /// The lines `-E -P` prints for `source`, each with its indentation.
    fn expect_spacing(source: &str, expected: &str) {
        for personality in ["--gcc-mode", "--clang-mode"] {
            assert_eq!(preprocessed(personality, source), expected, "{personality}");
        }
    }

    /// The tokens around a macro's expansion and its arguments are spaced as
    /// GCC 13.3's and Clang 23's `-E -P` space them.
    #[test]
    fn expansions_are_spaced_as_gcc_and_clang_space_them() {
        expect_spacing(
            concat!(
                "#define H(x) x\n",
                "#define O(x)(x)\n",
                "#define Q -x\n",
                "#define P(a,b) a+b\n",
                "#define P2(a,b) a + b\n",
                "#define ID(x) x\n",
                "#define W(x) [x]\n",
                "#define F(...) #__VA_OPT__(x)\n",
                "#define G(...) __VA_OPT__(x)\n",
                "h = H(1);\n",
                "o = O(2);\n",
                "t=H(1);\n",
                "u=Q;\n",
                "p = P(x , y);\n",
                "p2 = P2(x,y);\n",
                "i = ID(ID(1))+ID( 2 );\n",
                "w = W( a b );\n",
                "n = ID(-)ID(-);\n",
                "b = F(1);\n",
                "c = G(1);\n",
            ),
            concat!(
                "h = 1;\n",
                "o = (2);\n",
                "t=1;\n",
                "u=-x;\n",
                "p = x+y;\n",
                "p2 = x + y;\n",
                "i = 1 +2;\n",
                "w = [a b];\n",
                "n = - -;\n",
                "b = \"x\";\n",
                "c = x;\n",
            ),
        );
    }

    /// GCC's own tests of `-E` spacing, gcc.dg/cpp/spacing1.c without the
    /// invocation that spans lines, whose line placement differs, and
    /// spacing2.c: padding survives a failed search for a macro's `(`, and an
    /// empty macro leaves no space before the next line.
    #[test]
    fn padding_survives_looking_for_a_macro_call() {
        expect_spacing(
            concat!(
                "#define str(x) #x\n",
                "#define f(x) x\n",
                "#define glue(x, y) x ## y\n",
                "#define EMPTY\n",
                "#define A(x) B x\n",
                "#define B(x)\n",
                "#define C A\n",
                "#define D() A\n",
                "#define foo bar\n",
                "glue (EMPTY 4, 4) EMPTY;\n",
                "A(Q) C(Q) D()Q D():\n",
                "f\n",
                "bar\n",
                "A\n",
                "bad\n",
                "a = EMPTY\n",
                "foo..\n",
            ),
            " 44 ;\nB Q B Q A Q A:\nf\nbar\nA\nbad\na =\nbar..\n",
        );
    }

    /// A name or number stays apart from a prefixed literal after it, as in
    /// Clang. GCC 13.3 writes `returnL"x"`, which is other tokens; a wrong
    /// spacing is at worst cosmetic, and that is a compile error.
    #[test]
    fn a_prefixed_literal_does_not_paste_to_what_comes_before_it() {
        expect_spacing(
            "#define ID(x) x\nID(1)L\"x\" ID(return)u8\"y\" ID(x)L'a'\n",
            "1 L\"x\" return u8\"y\" x L'a'\n",
        );
    }

    /// GCC's gcc.dg/cpp/avoidpaste1.c and avoidpaste2.c: tokens that are
    /// already together stay together, and macros and arguments do not
    /// paste what surrounds them. `__COUNTER__` stands in for
    /// `__INCLUDE_LEVEL__`, which is not implemented.
    #[test]
    fn replacement_does_not_paste_what_surrounds_it() {
        expect_spacing(
            concat!(
                "#define f(x) x\n",
                "#define g\n",
                "#define tricky 1.0e ## -1\n",
                ":: :g: :f(): :f(^): tricky\n",
                ":f(:): .. .__COUNTER__ __COUNTER__.\n",
            ),
            ":: : : : : :^: 1.0e- 1\n: : : .. . 0 1 .\n",
        );
        expect_spacing(
            concat!(
                "#define EMPTY_WITH_LEADING_SPACE\n",
                "#define f(x, y) :x: -y##> -##y>\n",
                "#define g(x, y) :x: :y##2 2##y:\n",
                " EMPTY_WITH_LEADING_SPACE\n",
                "f(:,) \n",
                "g(2, 2)\n",
            ),
            ": : : - > - >\n:2: :22 22:\n",
        );
    }

    /// A wider matrix of expansions, arguments, `#`, `##`, `__VA_OPT__`,
    /// built-in macros and token pairs. The expected text is `gcc -E -P
    /// -std=gnu2x` from GCC 13.3, whose model both personalities follow, but
    /// for `c27`, where GCC's `nL"s"` is other tokens and bcc keeps Clang's;
    /// see the PR that added it for where Clang's own printer differs.
    #[test]
    fn expansion_matrix_is_spaced_as_gcc_spaces_it() {
        let source =
            include_str!("../fixtures/preprocessing/expansion_spacing.c").replace("\r\n", "\n");
        let expected = include_str!("../fixtures/preprocessing/expansion_spacing.expected")
            .replace("\r\n", "\n");
        expect_spacing(&source, &expected);
    }

    /// GCC's comma paste `, ## __VA_ARGS__` (and `args...`, `__VA_OPT__`,
    /// and the `x ## , ## __VA_ARGS__` form), with the variable arguments
    /// absent, empty or present, at the start, middle and end of a
    /// replacement list, followed by `)`, `]`, another expansion, a string
    /// or nothing, nested in another macro's argument, and stringified
    /// whole. The expected text is `gcc -E -P -std=gnu2x` from GCC 13.3,
    /// byte for byte the same as Clang 23's.
    #[test]
    fn gnu_comma_pastes_are_spaced_as_gcc_and_clang_space_them() {
        let source =
            include_str!("../fixtures/preprocessing/gnu_comma_spacing.c").replace("\r\n", "\n");
        let expected = include_str!("../fixtures/preprocessing/gnu_comma_spacing.expected")
            .replace("\r\n", "\n");
        expect_spacing(&source, &expected);
    }

    /// Where the comma is deleted with nothing pasted before it, the white
    /// space before it goes with it, as GCC's comma token takes its
    /// `PREV_WHITE` along; where it stays, the variable arguments keep the
    /// white space written before them, which `#` spells. GCC 13.3, GCC 14.2
    /// and Clang 23 print this text.
    #[test]
    fn deleted_gnu_comma_takes_its_space_along() {
        expect_spacing(
            concat!(
                "#define E(fmt, ...) f(fmt , ## __VA_ARGS__)\n",
                "#define N(fmt, args...) f(fmt , ## args)\n",
                "#define S(fmt, ...) f(fmt,##__VA_ARGS__)\n",
                "#define STR(x) #x\n",
                "#define XS(x) STR(x)\n",
                "#define CALL(m) m\n",
                "E(a) N(a) CALL(E(a)) XS(E(a)) XS(N(a)) XS(E(a, 1))\n",
                "XS(E(a,1)) XS(S(a, 1)) XS(S(a,1)) XS(S(a,  1 ,  2)) E(a,1) S(a, 1)\n",
                // An argument of white space alone keeps none: the
                // parenthesis that closes the call is no part of it.
                "#define N(fmt, args...) f(fmt, ## args)\n",
                "XS(S(a, )) XS(S(a,)) XS(E(a, )) XS(N(a, )) XS(S(a, (b))) XS(S(a, ( ))) S(a, ) \
                 E(a, )\n",
            ),
            concat!(
                "f(a) f(a) f(a) \"f(a)\" \"f(a)\" \"f(a , 1)\"\n",
                "\"f(a ,1)\" \"f(a, 1)\" \"f(a,1)\" \"f(a, 1 , 2)\" f(a ,1) f(a, 1)\n",
                "\"f(a,)\" \"f(a,)\" \"f(a ,)\" \"f(a,)\" \"f(a, (b))\" \"f(a, ( ))\" f(a,) f(a \
                 ,)\n",
            ),
        );
    }

    /// Variable arguments that begin with another macro's expansion, passed
    /// on by a macro that forwards them: GCC drops the padding that leads
    /// an argument, so only white space written before the token itself
    /// counts, where Clang keeps the space (GCC 14.2, Clang 23).
    #[test]
    fn forwarded_arguments_keep_their_space_as_each_compiler_does() {
        let source = concat!(
            "#define E(fmt, ...) f(fmt, ##__VA_ARGS__)\n",
            "#define S0(x) #x\n",
            "#define S(x) S0(x)\n",
            "#define NEST(F, ...) F(__VA_ARGS__)\n",
            "#define ALIAS 1\n",
            "S(NEST(E,a, ALIAS)) S(NEST(E,a, 1)) S(E(a, ALIAS))\n",
        );
        assert_eq!(
            preprocessed("--gcc-mode", source),
            "\"f(a,1)\" \"f(a, 1)\" \"f(a, 1)\"\n"
        );
        assert_eq!(
            preprocessed("--clang-mode", source),
            "\"f(a, 1)\" \"f(a, 1)\" \"f(a, 1)\"\n"
        );
    }

    /// `#` drops a final `\\` that would escape the closing quote and warns
    /// in GCC's and Clang's words, in every revision, through `__VA_OPT__`
    /// too (gcc.dg/cpp/strify2.c). C99 §6.10.3.2p2.
    #[test]
    fn stringizing_drops_a_final_backslash_with_a_warning() {
        let source = "#define S(x) #x\n#define V(...) #__VA_OPT__(\\)\n_Static_assert(sizeof \
                      S(\\) == 1, \"\");\n_Static_assert(sizeof S(a\\) == 2, \
                      \"\");\n_Static_assert(sizeof S(\\\\) == 2, \"\");\n_Static_assert(sizeof \
                      V(1) == 1, \"\");\n";
        let output = bcc(&["--std", "c23", "--input", source]);
        let warnings = text(&output);
        assert!(output.status.success(), "{warnings}");
        assert_eq!(
            warnings
                .matches("warning: invalid string literal, ignoring final '\\'")
                .count(),
            3,
            "{warnings}"
        );
        let output = bcc(&[
            "--std",
            "c99",
            "--input",
            "#define S(x) #x\nchar s[sizeof S(\\)];\n",
        ]);
        assert!(output.status.success(), "{}", text(&output));
    }

    #[test]
    fn definitions_keep_values_and_follow_command_line_order() {
        for standard in ["c17", "gnu17", "c23"] {
            clean(&bcc(&[
                "--std",
                standard,
                "-D",
                "DEFAULT",
                "-DVALUE=3",
                "-U",
                "VALUE",
                "-D",
                "VALUE=7",
                "-DF(x)=((x) + VALUE)",
                "-DTEXT=\"a = b\"",
                "-DEMPTY=",
                "--input",
                "#if DEFAULT != 1 || F(2) != 9\n#error order\n#endif\nconst char *s = TEXT; EMPTY \
                 int value;\n",
            ]));
        }
        clean(&bcc(&[
            "-DVALUE=3",
            "-UVALUE",
            "--input",
            "#ifdef VALUE\n#error still defined\n#endif\nint x;\n",
        ]));
        clean(&bcc(&[
            "-UWIN32",
            "--target=x86_64-w64-windows-gnu",
            "--input",
            "#ifdef WIN32\n#error predefined order\n#endif\nint x;\n",
        ]));
        clean(&bcc(&[
            "-DVALUE=7\n#error injected",
            "--input",
            "#if VALUE != 7\n#error value\n#endif\nint x;\n",
        ]));
    }

    #[test]
    #[expect(
        clippy::disallowed_macros,
        reason = "Test arguments contain literal line endings."
    )]
    fn definitions_truncate_at_line_endings() {
        for standard in ["c17", "gnu17", "c23"] {
            for ending in ["\r", "\n", "\r\n"] {
                for tail in ["", "#error injected"] {
                    let definition = format!("-DVALUE=7{ending}{tail}");
                    clean(&bcc(&[
                        "--std",
                        standard,
                        &definition,
                        "-DFOLLOWING=11",
                        "--input",
                        "#if VALUE != 7 || FOLLOWING != 11\n#error wrong definition\n#endif\nint \
                         n = VALUE;\n",
                    ]));
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_macros,
        reason = "Test arguments contain literal line endings."
    )]
    fn undefinitions_truncate_at_line_endings() {
        for standard in ["c17", "gnu17", "c23"] {
            for ending in ["\r", "\n", "\r\n"] {
                for tail in ["", "#error injected"] {
                    let undefinition = format!("VALUE{ending}{tail}");
                    clean(&bcc(&[
                        "--std",
                        standard,
                        "-DVALUE=7",
                        "-U",
                        &undefinition,
                        "-DFOLLOWING=11",
                        "--input",
                        "#ifdef VALUE\n#error still defined\n#endif\n#if FOLLOWING != 11\n#error \
                         lost following option\n#endif\nint n = FOLLOWING;\n",
                    ]));
                }
            }
        }
    }

    #[test]
    fn invalid_definitions_and_builtin_protections_are_diagnosed() {
        for option in ["-D1x", "-D", "-U"] {
            let result = if option == "-D" || option == "-U" {
                bcc(&[option])
            } else {
                bcc(&[option, "--input", "int following;\n"])
            };
            assert!(text(&result).contains("error:"), "{}", text(&result));
        }
        for option in ["-D__LINE__=7", "-U__LINE__", "-D__STDC__=0", "-U__STDC__"] {
            let result = bcc(&[option, "--input", "int following;\n"]);
            assert!(
                text(&result).contains("predefined macro"),
                "{}",
                text(&result)
            );
            assert!(
                text(&result).contains("<command line>"),
                "{}",
                text(&result)
            );
        }
    }

    #[test]
    fn definitions_enter_at_phase_three_without_splicing_or_trigraphs() {
        for definition in ["-DX=foo\\", "-DX=foo??/"] {
            clean(&bcc(&[
                "-std=c17",
                definition,
                "-DY=5",
                "--input",
                "#if Y != 5\n#error lost following option\n#endif\nint y = Y;\n",
            ]));
        }
        let result = bcc(&[
            "-std=c17",
            "-DTEXT=\"??=\"",
            "--tokens",
            "--input",
            "TEXT\n",
        ]);
        clean(&result);
        assert!(text(&result).contains("??="), "{}", text(&result));
    }

    #[test]
    fn command_line_token_provenance_is_stable() {
        let args = ["-DVALUE=unique_name", "--tokens", "--input", "VALUE\n"];
        let first = bcc(&args);
        clean(&first);
        assert_eq!(first.stderr, bcc(&args).stderr);
        assert!(
            text(&first).contains("<command line>:1:"),
            "{}",
            text(&first)
        );
    }

    /// Under `-E`, a return from a header after `#line 4294967295` records
    /// the line after the `#include`, past the largest line number: that
    /// once overflowed (found by the malformed-input sweep). The text marks
    /// the return at the largest number, as GCC prints it.
    #[test]
    fn returning_from_a_header_after_the_largest_line_number() {
        let directory =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/preprocessing-cli-line");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("header.h"), "int in_header;\n").unwrap();
        let input = directory.join("input.c");
        std::fs::write(
            &input,
            "#line 4294967295\n#include \"header.h\"\nint after;\n",
        )
        .unwrap();
        let output = bcc(&["-E", input.to_str().unwrap()]);
        clean(&output);
        let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        assert!(text.contains("int in_header;"), "{text}");
        assert!(text.contains("# 4294967295 \""), "{text}");
        assert!(text.contains("int after;"), "{text}");
    }

    #[test]
    fn forced_includes_follow_definitions_and_use_normal_lookup() {
        let directory =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/preprocessing-cli");
        std::fs::create_dir_all(directory.join("main")).unwrap();
        std::fs::write(
            directory.join("first header.h"),
            "#if VALUE != 9\n#error definition order\n#endif\n#define FROM_FIRST 5\nint \
             forced_declaration;\n",
        )
        .unwrap();
        std::fs::write(
            directory.join("second.h"),
            "#if FROM_FIRST != 5\n#error include order\n#endif\n#define FROM_SECOND 1\n",
        )
        .unwrap();
        std::fs::write(
            directory.join("main/input.c"),
            "#ifndef FROM_SECOND\n#error missing include\n#endif\nint main_declaration;\n",
        )
        .unwrap();
        let input = directory.join("main/input.c");
        let result = bcc(&[
            "--tokens",
            "-include",
            "first header.h",
            "-DVALUE=9",
            "-I",
            directory.to_str().unwrap(),
            "-include",
            "second.h",
            input.to_str().unwrap(),
        ]);
        clean(&result);
        assert!(
            text(&result).contains("forced_declaration"),
            "{}",
            text(&result)
        );
        let cwd_header = "target/preprocessing-cli/second.h";
        clean(&bcc(&[
            "-DFROM_FIRST=5",
            "-include",
            cwd_header,
            input.to_str().unwrap(),
        ]));
        let missing = bcc(&[
            "-include",
            "definitely-missing-forced-header.h",
            "--input",
            "int following;\n",
        ]);
        assert!(text(&missing).contains("error:"), "{}", text(&missing));
        assert!(
            text(&missing).contains("<command line>"),
            "{}",
            text(&missing)
        );
    }

    /// A header name macros write is glued from its tokens' spellings: a
    /// pp-number as written, and white space as each compiler keeps it.
    /// GCC 13.3 keeps only white space written next to the token after it,
    /// TCC 0.9.28 none, Clang 23 every white space. TCC also reads on until
    /// the joined text ends with `>`. Measured with each compiler's
    /// missing-header message.
    #[test]
    #[expect(
        clippy::disallowed_macros,
        reason = "The test formats its own sources and expected messages."
    )]
    fn expanded_header_names_keep_white_space_as_each_compiler_does() {
        let definitions =
            "#define funnyname 42test.h\n#define incdir tests/\n#define INC(n) <tests/n.h>\n";
        let rows = [
            (
                "INC(42test)",
                "tests/42test.h",
                "tests/42test.h",
                "tests/42test.h",
            ),
            (
                "< incdir funnyname >",
                "tests/42test.h",
                "tests/42test.h",
                " tests/ 42test.h ",
            ),
            (
                "<incdir/**/funnyname>",
                "tests/42test.h",
                "tests/42test.h",
                "tests/ 42test.h",
            ),
            ("< incdir x.h >", "tests/ x.h", "tests/x.h", " tests/ x.h "),
            ("< tests/x.h >", " tests/x.h", "tests/x.h", " tests/x.h "),
            ("<tests / x.h>", "tests / x.h", "tests/x.h", "tests / x.h"),
        ];
        for (operand, gcc, tcc, clang) in rows {
            for (personality, expected) in [
                ("--gcc-mode", format!(" {gcc}: No such file or directory")),
                ("--tcc-mode", format!("include file '{tcc}' not found")),
                ("--clang-mode", format!("'{clang}' file not found")),
            ] {
                let source = format!("{definitions}#define H {operand}\n#include H\n");
                let output = syntax_check(personality, &source);
                assert!(
                    text(&output).contains(&expected),
                    "{personality} {operand}: {}",
                    text(&output)
                );
            }
        }
        // TCC 0.9.28 drops white space beside an empty replacement too, and
        // ends the name only at a token whose spelling ends with `>`: `>>`
        // keeps one `>`, and `>=` continues the name.
        for (operand, tcc) in [
            ("< EMPTY tests/x.h EMPTY >", "tests/x.h"),
            ("<tests/a>>", "tests/a>"),
            ("<tests/a>=b>", "tests/a>=b"),
        ] {
            let source = format!("#define EMPTY\n#define H {operand}\n#include H\n");
            let output = syntax_check("--tcc-mode", &source);
            let expected = format!("include file '{tcc}' not found");
            assert!(
                text(&output).contains(&expected),
                "--tcc-mode {operand}: {}",
                text(&output)
            );
        }
    }

    /// `__FLT_EVAL_METHOD__` is 0 under both identities on every target, as
    /// the pinned Clang 23 and GCC 14 give it: an ordinary macro under GCC's
    /// identity, which `-dM` lists with GCC's `__FLT_EVAL_METHOD_TS_18661_3__`;
    /// Clang's built-in, which `-dM` does not list and `#undef` removes with a
    /// warning, under Clang's, which lacks the TS 18661-3 macro. No header is
    /// read, so the host's headers cannot change the text.
    #[test]
    fn the_evaluation_method_is_zero_under_both_identities_on_every_target() {
        let source = "m=__FLT_EVAL_METHOD__ ts=__FLT_EVAL_METHOD_TS_18661_3__\n#ifdef \
                      __FLT_EVAL_METHOD__\ndefd\n#endif\n#if __FLT_EVAL_METHOD__ == \
                      0\nzero\n#endif\nint x = __FLT_EVAL_METHOD__;\n";
        for target in TARGETS {
            for identity in ["clang", "gcc"] {
                for standard in ["c89", "gnu89", "c99", "gnu17", "c23"] {
                    let flags = mode_flags(target, identity, standard);
                    let flags = flags.each_ref().map(String::as_str);
                    let text = preprocessed_with(&flags, &["-E", "-P"], source);
                    let ts = if identity == "gcc" {
                        "0"
                    } else {
                        "__FLT_EVAL_METHOD_TS_18661_3__"
                    };
                    assert_eq!(
                        text,
                        format!("m=0 ts={ts}\ndefd\nzero\nint x = 0;\n"),
                        "{flags:?}"
                    );
                    let listing = preprocessed_with(&flags, &["-E", "-dM"], "");
                    let listed = listing
                        .lines()
                        .filter(|line| line.contains("__FLT_EVAL_METHOD"))
                        .collect::<Vec<_>>();
                    let expected: &[&str] = if identity == "gcc" {
                        &[
                            "#define __FLT_EVAL_METHOD_TS_18661_3__ 0",
                            "#define __FLT_EVAL_METHOD__ 0",
                        ]
                    } else {
                        &[]
                    };
                    assert_eq!(listed, expected, "{flags:?}");
                }
            }
        }
        let undefined = preprocessed_with(
            &["--compiler-identity=clang"],
            &["-E", "-P"],
            "#undef __FLT_EVAL_METHOD__\na=__FLT_EVAL_METHOD__\n#define __FLT_EVAL_METHOD__ \
             7\nb=__FLT_EVAL_METHOD__\n",
        );
        assert_eq!(undefined, "a=__FLT_EVAL_METHOD__\nb=7\n");
    }

    /// `<float.h>`'s `FLT_EVAL_METHOD` is 0 from C99 on, C23 included, and
    /// undefined before, under both identities on every target, as in Clang
    /// 23 and GCC 14. `-nostdlibinc` keeps the search to bcc's resource
    /// headers. MinGW-w64's `<float.h>`, which bcc's reads first on the
    /// hosted MinGW target, cannot change it: a stand-in that
    /// defines `FLT_EVAL_METHOD` as 2 gives the same lines, as it does under
    /// Clang 23 with the same header.
    #[test]
    fn float_h_gives_the_evaluation_method_from_c99_on_every_target() {
        let library = std::env::temp_dir()
            .join(format!("bcc-float-eval-{}", std::process::id()))
            .join("include");
        std::fs::create_dir_all(&library).unwrap();
        std::fs::write(
            library.join("float.h"),
            "#ifndef _FLOAT_H___\n#include_next <float.h>\n#endif\n#undef \
             FLT_EVAL_METHOD\n#define FLT_EVAL_METHOD 2\nint __windows_float_declaration;\n",
        )
        .unwrap();
        let library = library.to_str().unwrap().to_owned();
        let source = "#include <float.h>\nf=FLT_EVAL_METHOD\n";
        for target in TARGETS {
            for identity in ["clang", "gcc"] {
                for standard in ["c89", "gnu89", "c99", "gnu17", "c23"] {
                    let expected = if standard.ends_with("89") {
                        "f=FLT_EVAL_METHOD"
                    } else {
                        "f=0"
                    };
                    let flags = mode_flags(target, identity, standard);
                    let mut flags = flags.each_ref().map(String::as_str).to_vec();
                    flags.push("-nostdlibinc");
                    let marked = |text: String| {
                        text.lines()
                            .filter(|line| line.starts_with("f="))
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    let text = preprocessed_with(&flags, &["-E", "-P"], source);
                    assert_eq!(marked(text), expected, "{flags:?}");
                    // MinGW-w64 defines `__MINGW32__`; bcc's own command
                    // line claims `_MSC_VER` only with `-fms-extensions`.
                    let windows = target == "x86_64-w64-windows-gnu";
                    flags.extend(["-idirafter", library.as_str()]);
                    let text = preprocessed_with(&flags, &["-E", "-P"], source);
                    assert_eq!(
                        text.contains("__windows_float_declaration"),
                        windows,
                        "{flags:?}: {text}"
                    );
                    assert_eq!(marked(text), expected, "{flags:?}");
                }
            }
        }
    }

    const TARGETS: [&str; 6] = [
        "x86_64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
        "x86_64-w64-windows-gnu",
        "x86_64-pc-windows-msvc",
        "wasm32-unknown-unknown",
        "wasm32-wasip1",
    ];

    fn mode_flags(target: &str, identity: &str, standard: &str) -> [String; 3] {
        [
            format!("--target={target}"),
            format!("--compiler-identity={identity}"),
            format!("-std={standard}"),
        ]
    }

    /// `-x c -` with `flags` and then `mode`, for `source` on standard input;
    /// its standard output once the run has succeeded with at most warnings.
    fn preprocessed_with(flags: &[&str], mode: &[&str], source: &str) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(flags)
            .args(mode)
            .args(["-x", "c", "-"])
            .env("NO_COLOR", "1")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success() && !text(&output).contains("error:"),
            "{flags:?}: {}",
            text(&output)
        );
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
    }

    /// Checks `source`, read from standard input, under `personality`.
    fn syntax_check(personality: &str, source: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([personality, "-fsyntax-only", "-x", "c", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
    /// Clang's `__has_warning` (Opus 1.5's `celt/x86/x86cpu.h` reads it
    /// under `__clang__`) answers whether Clang 23's front end has the
    /// warning group an option names, from one or more concatenated
    /// ordinary string literals: a group with no warnings in it (`-Wabi`)
    /// too, a negated option or `-Weverything` not. The expected lines are
    /// the pinned Clang's `-E -P`. GCC has no such query.
    #[test]
    fn has_warning_answers_as_clang_does() {
        let source = concat!(
            "#ifdef __has_warning\ndefined\n#else\nundefined\n#endif\n",
            "#if __has_warning(\"-Wextra-semi-stmt\")\nsemi\n#endif\n",
            "#if __has_warning(\"-W\" \"unused\")\nconcatenated\n#endif\n",
            "#if !__has_warning(\"-Wno-unused\") && !__has_warning(\"-Weverything\") \\\n",
            "    && !__has_warning(\"-Wnot-a-group\")\nunknown\n#endif\n",
            "#if __has_warning(\"-Wabi\")\nempty\n#endif\n",
        );
        assert_eq!(
            preprocessed("--clang-mode", source),
            "defined\nsemi\nconcatenated\nunknown\nempty\n"
        );
        assert_eq!(
            preprocessed(
                "--gcc-mode",
                "#ifdef __has_warning\ndefined\n#else\nundefined\n#endif\n"
            ),
            "undefined\n"
        );
        let mut child = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["--clang-mode", "-E", "-P", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"#if __has_warning(u8\"-Wunused\")\n#endif\n")
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(!output.status.success());
        assert!(
            text(&output).contains("expected string literal in '__has_warning'"),
            "{}",
            text(&output)
        );
        // Clang replaces no macro in the operand.
        let mut child = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["--clang-mode", "-E", "-P", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"#define WW \"-Wunused\"\n#if __has_warning(WW)\n#endif\n")
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(!output.status.success());
        assert!(
            text(&output).contains("expected string literal in '__has_warning'"),
            "{}",
            text(&output)
        );
    }
    /// Every warning group `__has_warning` answers 1 for is one the Clang
    /// identity's command line and pragmas take, as Clang 23's do: `-W`,
    /// `-Wno-`, `-Werror=` and `#pragma clang diagnostic` name it without
    /// an unknown-option warning (`-Wreturn-local-addr`, Clang's alias of
    /// `-Wreturn-stack-address`, was the one bcc took for GCC's alone).
    #[test]
    fn every_group_has_warning_knows_is_an_option_clang_takes() {
        use std::fmt::Write as _;

        const GROUPS: &str =
            include_str!("../../src/cli/personality/options/clang-warning-groups.list");
        let names: Vec<&str> = GROUPS
            .lines()
            .skip(1)
            .map(|line| line.trim_start_matches('~'))
            .filter(|name| !name.is_empty())
            .collect();
        let mut source = String::new();
        for name in &names {
            writeln!(
                source,
                "#if !__has_warning(\"-W{name}\")\n#error {name}\n#endif\n#pragma clang \
                 diagnostic warning \"-W{name}\""
            )
            .unwrap();
        }
        source.push_str("int x;\n");
        assert!(names.len() > 1000, "{}", names.len());
        // A few hundred groups to a command line, which stays under
        // Windows' 32,767 characters; the pragmas go with the first.
        for (batch, chunk) in names.chunks(200).enumerate() {
            let mut args = vec!["--clang-mode".to_owned(), "-fsyntax-only".to_owned()];
            for name in chunk {
                args.push(format!("-W{name}"));
                args.push(format!("-Wno-{name}"));
                args.push(format!("-Werror={name}"));
            }
            args.extend(["-x".to_owned(), "c".to_owned(), "-".to_owned()]);
            let mut child = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(&args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let input = if batch == 0 {
                source.as_str()
            } else {
                "int x;\n"
            };
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
            let output = child.wait_with_output().unwrap();
            clean(&output);
        }
    }
}
