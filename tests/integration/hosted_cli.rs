//! The execution environment, header search order, resource-header chaining
//! and compiler identity, exercised through the CLI.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own command output and generated sources outside compilation."
)]
mod tests {
    use std::{
        fmt::Write as _,
        fs,
        path::{
            Path,
            PathBuf,
        },
        process::{
            Command,
            Output,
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

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    fn clean(output: &Output) {
        let text = stderr(output);
        assert!(
            output.status.success() && !text.contains("error:") && !text.contains("warning:"),
            "{text}"
        );
    }

    /// The identifiers in a `--tokens` dump, in order.
    fn identifiers(output: &Output) -> Vec<String> {
        stderr(output)
            .lines()
            .filter_map(|line| line.split_once("identifier `"))
            .map(|(_, rest)| rest.trim_end_matches('`').to_owned())
            .collect()
    }

    /// The directories a missing-header diagnostic lists, in order.
    fn searched(output: &Output) -> Vec<String> {
        stderr(output)
            .lines()
            .skip_while(|line| !line.contains("searched these directories:"))
            .skip(1)
            .take_while(|line| !line.contains("= help"))
            .map(|line| line.trim().to_owned())
            .collect()
    }

    /// A fresh directory under `target/` for one test's header trees.
    fn scratch(name: &str) -> PathBuf {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/hosted-cli")
            .join(name);
        drop(fs::remove_dir_all(&directory));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn arg(path: &Path) -> &str {
        path.to_str().unwrap()
    }

    fn clang_check(root: &Path, flags: &[&str], source: &str) -> Output {
        let input = root.join("oracle.c");
        write(&input, source);
        Command::new(clang())
            .args([
                "--target=x86_64-unknown-linux-gnu",
                "-nostdlibinc",
                "-fsyntax-only",
                "-Wnewline-eof",
            ])
            .args(flags)
            .arg(input)
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap()
    }

    #[test]
    fn system_header_backslash_include_keeps_lookup_under_pedantic_errors() {
        let system = scratch("backslash-system");
        write(&system.join("outer.h"), "#include \"sub\\inner.h\"\n");
        // Use the same spelled path as the include, interpreted by the host.
        write(&system.join(r"sub\inner.h"), "#define INNER 42\n");
        let source = "#include <outer.h>\nint x = INNER;\n";
        clean(&clang_check(
            &system,
            &["-std=c17", "-pedantic-errors", "-isystem", arg(&system)],
            source,
        ));
        clean(&bcc(&[
            "-std=c17",
            "-pedantic-errors",
            "-nostdlibinc",
            "-isystem",
            arg(&system),
            "--input",
            source,
        ]));
        // User headers keep the existing policy: allow resolves the name,
        // whereas deny reports the extension and skips lookup.
        clean(&bcc(&[
            "-std=c17",
            "-nostdlibinc",
            "-I",
            arg(&system),
            "--input",
            source,
        ]));
        let denied = stderr(&bcc(&[
            "-std=c17",
            "-pedantic-errors",
            "-nostdlibinc",
            "-I",
            arg(&system),
            "--input",
            source,
        ]));
        assert!(
            denied.contains("error: a backslash in a header name is an extension"),
            "{denied}"
        );
        assert!(
            denied.contains("identifier has no visible declaration: `INNER`"),
            "{denied}"
        );
    }

    #[test]
    fn duplicate_search_directories_keep_system_precedence() {
        let root = scratch("duplicate-system");
        let duplicate = root.join("duplicate");
        let alias = duplicate.join(".");
        write(&duplicate.join("ll.h"), "long long v;\n");
        for user in ["-I", "-iquote"] {
            for system in ["-isystem", "-idirafter"] {
                let flags = [
                    "-std=c89",
                    "-pedantic-errors",
                    user,
                    arg(&duplicate),
                    system,
                    arg(&alias),
                ];
                let source = "#include \"ll.h\"\n";
                let mut args = flags.to_vec();
                args.extend(["-nostdlibinc", "--input", source]);
                if user == "-I" {
                    // The -I duplicate is dropped: a system header.
                    clean(&clang_check(&root, &flags, source));
                    clean(&bcc(&args));
                } else {
                    // -iquote is a separate chain whose entries stay user
                    // entries, so both compilers report the extension.
                    assert!(!clang_check(&root, &flags, source).status.success());
                    let text = stderr(&bcc(&args));
                    assert!(
                        text.contains("error: 'long long' is a C99 extension"),
                        "{text}"
                    );
                }
            }
        }
    }

    #[test]
    fn quote_and_angled_search_groups_keep_their_distinct_visibility() {
        let root = scratch("quote-angled-visibility");
        write(&root.join("visible.h"), "int visible;\n");
        let flags = ["-iquote", arg(&root), "-I", arg(&root)];
        for source in ["#include <visible.h>\n", "#include \"visible.h\"\n"] {
            clean(&clang_check(&root, &flags, source));
            let mut args = flags.to_vec();
            args.extend(["-nostdlibinc", "--input", source]);
            clean(&bcc(&args));
        }
    }

    #[test]
    fn duplicate_search_directories_do_not_revisit_include_next_wrappers() {
        let root = scratch("duplicate-next");
        let duplicate = root.join("duplicate");
        let final_directory = root.join("final");
        write(
            &duplicate.join("w.h"),
            "struct S { int member; };\n#include_next <w.h>\n",
        );
        write(&final_directory.join("w.h"), "int final_value;\n");
        let source = "#include <w.h>\nstruct S x;\n";
        for flags in [
            vec![
                "-pedantic-errors",
                "-I",
                arg(&duplicate),
                "-isystem",
                arg(&duplicate),
                "-isystem",
                arg(&final_directory),
            ],
            vec![
                "-I",
                arg(&duplicate),
                "-I",
                arg(&duplicate),
                "-I",
                arg(&final_directory),
            ],
            vec![
                "-isystem",
                arg(&duplicate),
                "-isystem",
                arg(&duplicate),
                "-isystem",
                arg(&final_directory),
            ],
            vec![
                "-idirafter",
                arg(&duplicate),
                "-idirafter",
                arg(&duplicate),
                "-idirafter",
                arg(&final_directory),
            ],
        ] {
            clean(&clang_check(&root, &flags, source));
            let mut args = flags;
            args.extend(["-nostdlibinc", "--input", source]);
            clean(&bcc(&args));
        }
    }

    #[test]
    fn pragma_operator_marks_system_header_from_its_physical_invocation() {
        let root = scratch("pragma-offset");
        let source = "#define MARK_SYSTEM _Pragma(\"GCC system_header\")\n#include \"ph.h\"\n";
        for pragma in [
            "#pragma GCC system_header",
            "_Pragma(\"GCC system_header\")",
            "MARK_SYSTEM",
        ] {
            write(
                &root.join("ph.h"),
                &format!("long long before;\n{pragma}\nlong long after;\n"),
            );
            let flags = ["-std=c89", "-pedantic-errors", "-I", arg(&root)];
            let oracle = clang_check(&root, &flags, source);
            let expected = stderr(&oracle);
            assert_eq!(expected.matches("error:").count(), 1, "{expected}");
            assert!(expected.contains("ph.h:1:1"), "{expected}");
            let mut args = flags.to_vec();
            args.extend(["-nostdlibinc", "--input", source]);
            let text = stderr(&bcc(&args));
            assert_eq!(
                text.matches("error: 'long long'").count(),
                1,
                "{pragma}: {text}"
            );
            assert!(text.contains("ph.h:1:6"), "{pragma}: {text}");
            assert!(!text.contains("ph.h:3:6"), "{pragma}: {text}");
        }
    }

    #[test]
    fn line_presumed_names_do_not_change_physical_system_header_status() {
        let root = scratch("line-system-status");
        for name in ["<built-in>/float.h", "virtual.h"] {
            let source = format!("#include <float.h>\n#line 10 \"{name}\"\nint $ = 0;");
            let flags = ["-std=c17", "-pedantic-errors"];
            let expected = stderr(&clang_check(&root, &flags, &source));
            assert!(expected.contains("'$' in identifier"), "{expected}");
            assert!(expected.contains("no newline at end of file"), "{expected}");
            let text = stderr(&bcc(&[
                "-std=c17",
                "-pedantic-errors",
                "-Wnewline-eof",
                "-nostdlibinc",
                "--input",
                &source,
            ]));
            assert!(text.contains("'$' is a GNU extension"), "{name}: {text}");
            assert!(text.contains("no newline at end of file"), "{name}: {text}");
            assert!(text.contains(&format!("{name}:10:")), "{name}: {text}");
        }
        // Renaming a physical system header must also retain suppression.
        write(
            &root.join("mapped.h"),
            "#line 10 \"virtual.h\"\nlong long value;",
        );
        let flags = ["-std=c89", "-pedantic-errors", "-isystem", arg(&root)];
        let source = "#include <mapped.h>\n";
        clean(&clang_check(&root, &flags, source));
        let mut args = flags.to_vec();
        args.extend(["-Wnewline-eof", "-nostdlibinc", "--input", source]);
        clean(&bcc(&args));
        // A pragma after a rename still starts suppression at its physical
        // offset, even for earlier tokens carrying the same presumed identity.
        write(
            &root.join("mapped.h"),
            "long long before;\n#line 10 \"virtual.h\"\nlong long between;\n#pragma GCC \
             system_header\nlong long after;",
        );
        let flags = ["-std=c89", "-pedantic-errors", "-I", arg(&root)];
        let expected = stderr(&clang_check(&root, &flags, source));
        assert_eq!(expected.matches("error:").count(), 2, "{expected}");
        let mut args = flags.to_vec();
        args.extend(["-Wnewline-eof", "-nostdlibinc", "--input", source]);
        let text = stderr(&bcc(&args));
        assert_eq!(text.matches("error: 'long long'").count(), 2, "{text}");
        assert!(text.contains("mapped.h:1:6"), "{text}");
        assert!(text.contains("virtual.h:10:6"), "{text}");
        assert!(!text.contains("no newline at end of file"), "{text}");
    }

    #[test]
    fn line_naming_the_physical_file_keeps_quoting_its_text() {
        let root = scratch("line-same-file");
        write(
            &root.join("same.c"),
            "int a;\n#line 10 \"same.c\"\nint b = undeclared;\n",
        );
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["-nostdlibinc", "same.c"])
            .current_dir(&root)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let text = stderr(&output);
        assert!(text.contains("--> same.c:10:9"), "{text}");
        assert!(text.contains("int b = undeclared;"), "{text}");
    }

    #[test]
    fn execution_environment_is_hosted_unless_freestanding_and_the_last_flag_wins() {
        let source =
            "#if __STDC_HOSTED__ == 1\nhosted\n#elif __STDC_HOSTED__ == 0\nfreestanding\n#endif\n";
        for (flags, expected) in [
            (&[][..], "hosted"),
            (&["-ffreestanding"][..], "freestanding"),
            (&["-fhosted"][..], "hosted"),
            (&["-ffreestanding", "-fhosted"][..], "hosted"),
            (&["-fhosted", "-ffreestanding"][..], "freestanding"),
            (
                &["-std=c89", "-pedantic-errors", "-ffreestanding"][..],
                "freestanding",
            ),
        ] {
            let mut args = flags.to_vec();
            args.extend(["--tokens", "--input", source]);
            let output = bcc(&args);
            clean(&output);
            assert_eq!(identifiers(&output), [expected], "{flags:?}");
        }
    }

    #[test]
    fn main_signature_is_checked_only_in_a_hosted_environment() {
        let source = "void main(void) {}\n";
        let hosted = bcc(&["--input", source]);
        assert!(
            stderr(&hosted).contains("return type of 'main' is not 'int'"),
            "{hosted:?}"
        );
        clean(&bcc(&["-ffreestanding", "--input", source]));
    }

    #[test]
    fn resource_headers_chain_to_a_glibc_like_library_only_when_hosted() {
        let sysroot = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hosted/sysroot");
        let probe = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hosted/probe.c");
        for mode in [
            "-std=gnu99",
            "-std=gnu17",
            "-std=c99",
            "-std=c11",
            "-std=c23",
        ] {
            for environment in ["-fhosted", "-ffreestanding"] {
                let output = bcc(&[mode, environment, "--sysroot", sysroot, probe]);
                clean(&output);
            }
        }
        // Without the library the hosted resource headers stand alone.
        let output = bcc(&[
            "-nostdlibinc",
            "--input",
            "#include <limits.h>\n#include <stdint.h>\n_Static_assert(MB_LEN_MAX == 4, \
             \"\");\n_Static_assert(sizeof(int64_t) == 8, \"\");\n",
        ]);
        clean(&output);
    }

    #[test]
    fn headers_from_system_directories_withhold_warnings_and_extensions_but_not_errors() {
        let root = scratch("system-headers");
        // One header per search group, each warning about an undefined
        // name and using `long long`, a C99 extension in C89.
        let groups = [
            ("quote", "-iquote", false),
            ("user", "-I", false),
            ("cpath", "CPATH", false),
            ("system", "-isystem", true),
            ("c-include-path", "C_INCLUDE_PATH", true),
            ("sysroot/usr/include", "--sysroot", true),
            ("after", "-idirafter", true),
        ];
        let mut source = String::new();
        for (directory, _, _) in groups {
            let name = directory.replace(['/', '-'], "_");
            write(
                &root.join(directory).join(format!("{name}.h")),
                &format!("#if UNDEFINED_IN_{name}\n#endif\nlong long {name}_value;\n"),
            );
            writeln!(source, "#include \"{name}.h\"").unwrap();
        }
        let mut args = vec![
            "-std=c89".to_owned(),
            "-pedantic-errors".to_owned(),
            "-Wundef".to_owned(),
        ];
        for (directory, flag, _) in groups {
            match flag {
                | "CPATH" | "C_INCLUDE_PATH" => {},
                | "--sysroot" =>
                    args.extend([flag.to_owned(), arg(&root.join("sysroot")).to_owned()]),
                | _ => args.extend([flag.to_owned(), arg(&root.join(directory)).to_owned()]),
            }
        }
        args.extend(["--input".to_owned(), source]);
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(&args)
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .env("CPATH", root.join("cpath"))
            .env("C_INCLUDE_PATH", root.join("c-include-path"))
            .output()
            .unwrap();
        let text = stderr(&output);
        for (directory, flag, system) in groups {
            let name = directory.replace(['/', '-'], "_");
            assert_eq!(
                !text.contains(&format!("UNDEFINED_IN_{name}")),
                system,
                "{flag}: {text}"
            );
            assert_eq!(
                !text.contains(&format!("{name}.h:3:6")),
                system,
                "{flag}: {text}"
            );
        }
        // Errors are never withheld.
        write(&root.join("system").join("broken.h"), "int broken = ;\n");
        let output = bcc(&[
            "-isystem",
            arg(&root.join("system")),
            "--input",
            "#include <broken.h>\n",
        ]);
        assert!(stderr(&output).contains("error:"), "{output:?}");
    }

    #[test]
    fn float_h_chains_only_for_windows_runtimes_and_keeps_the_targets_values() {
        // MinGW-w64's <float.h> adds Windows definitions and would chain to
        // GCC's own unless that header's guard, `_FLOAT_H___`, is defined.
        let library = scratch("mingw-float").join("include");
        write(
            &library.join("float.h"),
            "#ifndef _FLOAT_H___\n#include_next <float.h>\n#endif\n#define FLT_DIG 99\n#define \
             _MCW_EM 0x0008001F\n",
        );
        let check = "#include <float.h>\n_Static_assert(FLT_DIG == 6, \"\");\n#ifdef \
                     _MCW_EM\nwindows_additions\n#endif\n";
        for (prefix, expected) in [
            ("#define __MINGW32__ 1\n", &["windows_additions"][..]),
            ("", &[][..]),
        ] {
            let source = format!("{prefix}{check}");
            for flags in [&["-fhosted"][..], &["-ffreestanding"][..]] {
                let mut args = flags.to_vec();
                args.extend(["-idirafter", arg(&library), "--tokens", "--input", &source]);
                let output = bcc(&args);
                clean(&output);
                let hosted = flags == ["-fhosted"];
                assert_eq!(
                    identifiers(&output),
                    if hosted { expected } else { &[] },
                    "{prefix:?} {flags:?}"
                );
            }
        }
        // The MSVC target claims MSVC, whose runtime chains the same way;
        // `-fms-extensions` elsewhere does not claim it, as in Clang.
        for (target, expected) in [
            (
                "--target=x86_64-pc-windows-msvc",
                &["windows_additions"][..],
            ),
            ("--target=x86_64-unknown-linux-gnu", &[][..]),
        ] {
            let output = bcc(&[
                target,
                "-fms-extensions",
                "-idirafter",
                arg(&library),
                "--tokens",
                "--input",
                check,
            ]);
            clean(&output);
            assert_eq!(identifiers(&output), expected, "{target}");
        }
    }

    #[test]
    fn mm_malloc_h_allocates_through_each_runtimes_aligned_allocator() {
        // Strict modes reject a call to an undeclared function, so each
        // allocator the header calls must be declared for its target.
        let use_ =
            "void *f(void) {\n  void *p = _mm_malloc(64, 16);\n  _mm_free(p);\n  return p;\n}\n";
        let root = scratch("mm-malloc");
        let stdlib = "#include <stddef.h>\nvoid *malloc(size_t);\nvoid free(void *);\n";
        // A POSIX library declares posix_memalign only on request; the header
        // declares it itself, as Clang's does.
        let posix = root.join("posix");
        write(&posix.join("stdlib.h"), stdlib);
        // MinGW-w64's <malloc.h> declares its aligned allocator and then
        // includes <mm_malloc.h>, which includes <malloc.h> again.
        let mingw = root.join("mingw");
        write(&mingw.join("stdlib.h"), stdlib);
        write(
            &mingw.join("malloc.h"),
            "#ifndef _MALLOC_H_\n#define _MALLOC_H_\n#include <stddef.h>\nvoid \
             *__mingw_aligned_malloc(size_t, size_t);\nvoid __mingw_aligned_free(void \
             *);\n#include <mm_malloc.h>\n#endif\n",
        );
        // The MSVC runtime's <malloc.h> declares `_aligned_malloc`, and may
        // define both names as macros, which the header then leaves alone.
        let msvc = root.join("msvc");
        write(&msvc.join("stdlib.h"), stdlib);
        write(
            &msvc.join("malloc.h"),
            "#include <stddef.h>\nvoid *_aligned_malloc(size_t, size_t);\nvoid _aligned_free(void \
             *);\n#ifdef MM_MACROS\n#define _mm_malloc(a, b) _aligned_malloc(a, b)\n#define \
             _mm_free(a) _aligned_free(a)\n#endif\n",
        );
        for standard in ["-std=c99", "-std=c17", "-std=gnu17"] {
            for (flags, library, include) in [
                (
                    &["--target=x86_64-unknown-linux-gnu"][..],
                    &posix,
                    "mm_malloc.h",
                ),
                (&["--target=x86_64-w64-windows-gnu"][..], &mingw, "malloc.h"),
                (
                    &["--target=x86_64-w64-windows-gnu"][..],
                    &mingw,
                    "mm_malloc.h",
                ),
                (
                    &["--target=x86_64-pc-windows-msvc", "-fms-extensions"][..],
                    &msvc,
                    "mm_malloc.h",
                ),
            ] {
                for prefix in ["", "#define MM_MACROS\n"] {
                    let source = format!("{prefix}#include <{include}>\n{use_}");
                    let mut args = vec![standard];
                    args.extend_from_slice(flags);
                    args.extend(["-idirafter", arg(library), "--input", &source]);
                    clean(&bcc(&args));
                }
            }
        }
    }

    /// One directory per search group. Each holds `chain.h`, which names
    /// its group and continues with `#include_next`, so a lookup records
    /// every place it visits in order; the last group ends the chain.
    struct SearchTree {
        root:   PathBuf,
        quote:  PathBuf,
        user:   PathBuf,
        cpath:  PathBuf,
        system: PathBuf,
        c_path: PathBuf,
        after:  PathBuf,
    }

    impl SearchTree {
        fn new(name: &str) -> Self {
            let root = scratch(name);
            let tree = Self {
                quote: root.join("quote"),
                user: root.join("user"),
                cpath: root.join("cpath"),
                system: root.join("system"),
                c_path: root.join("c-path"),
                after: root.join("after"),
                root,
            };
            for (directory, name) in [
                (tree.quote.clone(), "quote_dir"),
                (tree.user.clone(), "user_dir"),
                (tree.cpath.clone(), "cpath_dir"),
                (tree.system.clone(), "isystem_dir"),
                (tree.c_path.clone(), "c_include_path_dir"),
                (
                    tree.sysroot().join("usr/local/include"),
                    "usr_local_include",
                ),
                (tree.sysroot().join("usr/include"), "usr_include"),
            ] {
                write(
                    &directory.join("chain.h"),
                    &format!("{name}\n#include_next <chain.h>\n"),
                );
            }
            write(&tree.after.join("chain.h"), "idirafter_dir\n");
            // Resource header names in a group before the resource directory
            // and in the C library after it.
            write(&tree.c_path.join("stddef.h"), "c_include_path_stddef\n");
            write(
                &tree.sysroot().join("usr/include/stdbool.h"),
                "libc_stdbool\n",
            );
            tree
        }

        fn sysroot(&self) -> PathBuf {
            self.root.join("sysroot")
        }

        fn run(&self, flags: &[&str], source: &str) -> Output {
            let sysroot = self.sysroot();
            let mut args = vec![
                "-iquote",
                arg(&self.quote),
                "-isystem",
                arg(&self.system),
                "-I",
                arg(&self.user),
                "-idirafter",
                arg(&self.after),
                "--sysroot",
                arg(&sysroot),
            ];
            args.extend_from_slice(flags);
            args.extend(["--tokens", "--input", source]);
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(&args)
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE")
                .env("CPATH", &self.cpath)
                .env("C_INCLUDE_PATH", &self.c_path)
                .output()
                .unwrap()
        }
    }

    #[test]
    fn header_search_follows_clang_with_the_resource_directory_before_the_library() {
        let tree = SearchTree::new("order");
        let output = tree.run(&[], "#include \"chain.h\"\n");
        clean(&output);
        assert_eq!(
            identifiers(&output),
            [
                "quote_dir",
                "user_dir",
                "cpath_dir",
                "isystem_dir",
                "c_include_path_dir",
                "usr_local_include",
                "usr_include",
                "idirafter_dir",
            ]
        );
        // `<…>` skips the `-iquote` directory.
        let output = tree.run(&[], "#include <chain.h>\n");
        clean(&output);
        assert_eq!(identifiers(&output)[0], "user_dir");
        // Command-line and environment groups precede the resource
        // directory, which precedes the C library.
        let output = tree.run(&[], "#include <stddef.h>\n#include <stdbool.h>\nbool\n");
        clean(&output);
        let text = stderr(&output);
        assert_eq!(identifiers(&output), ["c_include_path_stddef"], "{text}");
        assert!(text.contains("<built-in>/stdbool.h"), "{text}");
    }

    #[test]
    fn nostdinc_options_remove_the_resource_and_library_directories() {
        let tree = SearchTree::new("nostdinc");
        for (flag, resource, library) in [
            ("-nostdinc", false, false),
            ("--nostdinc", false, false),
            ("-nobuiltininc", false, true),
            ("-nostdlibinc", true, false),
        ] {
            let output = tree.run(&[flag], "#include <chain.h>\n");
            clean(&output);
            let visited = identifiers(&output);
            assert_eq!(
                visited.iter().any(|name| name.starts_with("usr_")),
                library,
                "{flag}: {visited:?}"
            );
            // `-idirafter` is the user's and stays.
            assert_eq!(visited.last().unwrap(), "idirafter_dir", "{flag}");
            let output = tree.run(&[flag], "#include <stdbool.h>\nbool\n");
            let text = stderr(&output);
            assert_eq!(text.contains("<built-in>/stdbool.h"), resource, "{flag}");
            assert_eq!(
                identifiers(&output).first().map(String::as_str) == Some("libc_stdbool"),
                !resource && library,
                "{flag}: {text}"
            );
        }
    }

    #[test]
    fn search_options_accept_gcc_and_clang_spellings() {
        let root = scratch("spellings");
        let probe = root.join("probe");
        write(&probe.join("probe.h"), "found_probe\n");
        let joined_i = format!("-I{}", arg(&probe));
        let joined_isystem = format!("-isystem{}", arg(&probe));
        let joined_iquote = format!("-iquote{}", arg(&probe));
        let joined_idirafter = format!("-idirafter{}", arg(&probe));
        let equals = format!("--isystem={}", arg(&probe));
        for (args, include) in [
            (vec![joined_i.as_str()], "<probe.h>"),
            (vec![joined_isystem.as_str()], "<probe.h>"),
            (vec![joined_iquote.as_str()], "\"probe.h\""),
            (vec!["-iquote", arg(&probe)], "\"probe.h\""),
            (vec![joined_idirafter.as_str()], "<probe.h>"),
            (vec!["--include-directory", arg(&probe)], "<probe.h>"),
            (vec!["-idirafter", arg(&probe)], "<probe.h>"),
            (vec![equals.as_str()], "<probe.h>"),
        ] {
            let source = format!("#include {include}\n");
            let mut full = args.clone();
            full.extend(["--tokens", "--input", &source]);
            let output = bcc(&full);
            clean(&output);
            assert_eq!(identifiers(&output), ["found_probe"], "{args:?}");
        }
        // A missing header lists every place in order, the library last.
        let sysroot = format!("--sysroot={}", arg(&root));
        let output = bcc(&[
            &sysroot,
            "-I",
            arg(&probe),
            "--input",
            "#include <absent.h>\n",
        ]);
        assert_eq!(
            searched(&output),
            [
                probe.display().to_string(),
                "<built-in>".to_owned(),
                root.join("usr")
                    .join("local")
                    .join("include")
                    .display()
                    .to_string(),
                root.join("usr").join("include").display().to_string(),
            ],
            "{}",
            stderr(&output)
        );
    }

    /// The GNU identity and inline-semantics macros Clang predefines.
    const GNU_IDENTITY: [&str; 5] = [
        "__GNUC__",
        "__GNUC_MINOR__",
        "__GNUC_PATCHLEVEL__",
        "__GNUC_GNU_INLINE__",
        "__GNUC_STDC_INLINE__",
    ];

    /// Clang's own identity macros, which bcc claims for every target.
    const CLANG_IDENTITY: [&str; 9] = [
        "__clang__",
        "__clang_major__",
        "__clang_minor__",
        "__clang_patchlevel__",
        "__clang_version__",
        "__clang_literal_encoding__",
        "__clang_wide_literal_encoding__",
        "__llvm__",
        "__VERSION__",
    ];

    /// `(name, value)` for each defined name of `names`, as bcc predefines
    /// them with `args`.
    fn bcc_identity(args: &[&str], names: &[&str]) -> Vec<(String, String)> {
        let mut source = String::new();
        for name in names {
            writeln!(source, "#ifdef {name}\nfound{name} {name}\n#endif").unwrap();
        }
        let mut args = args.to_vec();
        args.extend(["--tokens", "--input", &source]);
        let output = bcc(&args);
        clean(&output);
        let text = stderr(&output);
        let mut lines = text.lines();
        let mut defined = Vec::new();
        while let Some(line) = lines.next() {
            if let Some((_, name)) = line.split_once("identifier `found") {
                let value = lines.next().unwrap();
                let value = match value.split_once("string literal ") {
                    | Some((_, literal)) => literal,
                    | None => value.split('`').nth(1).unwrap(),
                };
                defined.push((name.trim_end_matches('`').to_owned(), value.to_owned()));
            }
        }
        defined
    }

    fn clang() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(if cfg!(windows) {
            "target/llvm/bin/clang.exe"
        } else {
            "target/llvm/bin/clang"
        })
    }

    #[test]
    fn every_mode_and_target_claims_the_gnu_and_clang_identity_clang_claims() {
        for mode in [
            "-std=c89",
            "-std=iso9899:199409",
            "-std=c99",
            "-std=c11",
            "-std=c17",
            "-std=c23",
            "-std=c2y",
            "-std=gnu89",
            "-std=gnu99",
            "-std=gnu11",
            "-std=gnu17",
            "-std=gnu23",
            "-std=gnu2y",
        ] {
            for target in [
                "x86_64-unknown-linux-gnu",
                "x86_64-unknown-linux-musl",
                "x86_64-w64-windows-gnu",
                "x86_64-pc-windows-msvc",
            ] {
                // Clang's MSVC target drops the GNU claim; bcc keeps it, and
                // the rest of this file checks that separately.
                let mut names = CLANG_IDENTITY.to_vec();
                if !target.ends_with("msvc") {
                    names.extend(GNU_IDENTITY);
                }
                let target = format!("--target={target}");
                let dump = Command::new(clang())
                    .args([
                        target.as_str(),
                        mode,
                        "-dM",
                        "-E",
                        "-x",
                        "c",
                        if cfg!(windows) { "NUL" } else { "/dev/null" },
                    ])
                    .output()
                    .unwrap();
                assert!(dump.status.success());
                let mut expected: Vec<_> = String::from_utf8_lossy(&dump.stdout)
                    .lines()
                    .filter_map(|line| {
                        let (name, value) = line.strip_prefix("#define ")?.split_once(' ')?;
                        names
                            .contains(&name)
                            .then(|| (name.to_owned(), value.to_owned()))
                    })
                    .collect();
                let mut actual = bcc_identity(&[&target, mode], &names);
                expected.sort();
                actual.sort();
                assert_eq!(actual, expected, "{mode} {target}");
            }
        }
    }

    #[test]
    fn clang_feature_queries_match_clang_for_implemented_features() {
        let names = [
            "c_alignas",
            "c_alignof",
            "c_atomic",
            "c_generic_selections",
            "c_static_assert",
            "c_thread_local",
            "__c_static_assert__",
            "attribute_deprecated_with_message",
            "attribute_overloadable",
            "overloadable_unmarked",
            "__attribute_deprecated_with_message__",
            "address_sanitizer",
            "blocks",
            "no_such_feature",
        ];
        let mut source = String::new();
        for (index, name) in names.iter().enumerate() {
            for query in ["feature", "extension"] {
                writeln!(source, "#if __has_{query}({name})\n{query}{index}\n#endif").unwrap();
            }
        }
        let path = std::env::temp_dir().join(format!("bcc-has-feature-{}.c", std::process::id()));
        fs::write(&path, &source).unwrap();
        for mode in [
            "-std=c89",
            "-std=c99",
            "-std=gnu99",
            "-std=c11",
            "-std=gnu17",
            "-std=c23",
        ] {
            let output = bcc(&[mode, "--tokens", "--input", &source]);
            clean(&output);
            let actual = identifiers(&output);
            let reference = Command::new(clang())
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    mode,
                    "-E",
                    "-P",
                    "-x",
                    "c",
                ])
                .arg(&path)
                .output()
                .unwrap();
            assert!(reference.status.success());
            let expected: Vec<String> = String::from_utf8_lossy(&reference.stdout)
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            assert_eq!(actual, expected, "{mode}");
        }
        // Clang features bcc does not implement answer 0.
        let output = bcc(&[
            "--tokens",
            "--input",
            "#if __has_feature(address_sanitizer) || __has_extension(nullability)\nyes\n#endif\n",
        ]);
        clean(&output);
        assert_eq!(identifiers(&output), Vec::<String>::new());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn msvc_identity_needs_the_umbrella_flag_and_clang_is_always_claimed() {
        let source = "#ifdef _MSC_VER\nms _MSC_VER _MSC_FULL_VER _MSC_BUILD \
                      _MSC_EXTENSIONS\n#endif\n#ifdef __clang__\nclang\n#endif\n#if __bcc__ == 1 \
                      && defined __bcc_version__\nbcc __bcc_major__ __bcc_minor__ \
                      __bcc_patchlevel__\n#endif\n";
        let constants = |output: &Output| -> Vec<String> {
            stderr(output)
                .lines()
                .filter_map(|line| line.split('`').nth(1))
                .map(str::to_owned)
                .collect()
        };
        let version = [
            env!("CARGO_PKG_VERSION_MAJOR"),
            env!("CARGO_PKG_VERSION_MINOR"),
            env!("CARGO_PKG_VERSION_PATCH"),
        ];
        for mode in ["-std=c99", "-std=gnu17"] {
            let output = bcc(&[
                mode,
                "--target=x86_64-pc-windows-msvc",
                "-fms-extensions",
                "--tokens",
                "--input",
                source,
            ]);
            clean(&output);
            let mut expected = vec!["ms", "1933", "193300000", "1", "1", "clang", "bcc"];
            expected.extend(version);
            assert_eq!(constants(&output), expected, "{mode}");
            // As in Clang, only the MSVC target claims MSVC.
            for flags in [
                &["-fms-declspec"][..],
                &["-fms-extensions", "-fno-ms-extensions"][..],
                &[][..],
                &["-fms-extensions"][..],
                &["--target=x86_64-w64-windows-gnu", "-fms-extensions"][..],
            ] {
                let mut args = vec![mode];
                args.extend_from_slice(flags);
                args.extend(["--tokens", "--input", source]);
                let output = bcc(&args);
                clean(&output);
                let mut expected = vec!["clang", "bcc"];
                expected.extend(version);
                assert_eq!(constants(&output), expected, "{mode} {flags:?}");
            }
        }
    }

    /// Clang's driver turns Microsoft extensions on for the MSVC target, and
    /// with them `_MSC_VER`; `clang -cc1` and bcc's own command line leave
    /// them to `-fms-extensions` (`language-standards.md`). The Clang, zig cc
    /// and icx personalities follow the driver, before the command line's
    /// own options. Without the claim, `<intrin.h>` names the flag on that
    /// target, and the other bundled headers that test `_MSC_VER` keep to
    /// themselves.
    #[test]
    fn the_msvc_target_claims_msvc_by_default_only_as_clangs_driver() {
        let macros = |args: &[&str]| {
            let mut all = args.to_vec();
            all.extend(["-nostdlibinc", "-dM", "-E", "-x", "c", "-"]);
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(&all)
                .env("NO_COLOR", "1")
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            clean(&output);
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            [
                "#define _MSC_VER 1933",
                "#define _MSC_FULL_VER 193300000",
                "#define _MSC_EXTENSIONS 1",
            ]
            .iter()
            .filter(|definition| text.lines().any(|line| line == **definition))
            .count()
        };
        let msvc = "--target=x86_64-pc-windows-msvc";
        let mingw = "--target=x86_64-w64-windows-gnu";
        for (args, claimed) in [
            (&[msvc][..], 0),
            (&[msvc, "-fms-extensions"], 3),
            (&["--clang-mode", msvc], 3),
            (&["--clang-mode", msvc, "-fno-ms-extensions"], 0),
            (&["--zig-cc-mode", "-target", "x86_64-windows-msvc"], 3),
            (&["--icx-mode", msvc], 3),
            (&["--clang-mode", mingw], 0),
            (&["--clang-mode", "--target=x86_64-unknown-linux-gnu"], 0),
        ] {
            assert_eq!(macros(args), claimed, "{args:?}");
        }
        let intrinsics = bcc(&[
            msvc,
            "-nostdlibinc",
            "-E",
            "--input",
            "#include <intrin.h>\n",
        ]);
        assert!(!intrinsics.status.success());
        assert!(
            stderr(&intrinsics).contains("which need -fms-extensions on this target"),
            "{}",
            stderr(&intrinsics)
        );
        let output = bcc(&[
            msvc,
            "-nostdlibinc",
            "-fsyntax-only",
            "--input",
            "#include <float.h>\n#include <stdatomic.h>\n#include \
             <stddef.h>\n_Static_assert(DBL_MANT_DIG == 53 && LDBL_MANT_DIG == 53, \
             \"\");\natomic_int a; size_t n; wchar_t w;\n",
        ]);
        clean(&output);
        // The diagnostic follows the target, not `_WIN32`, which the command
        // line may define or remove: elsewhere the headers still take the
        // next header, as Clang's do.
        let fallback = scratch("intrinsic-fallback");
        write(&fallback.join("intrin.h"), "fallback_intrin\n");
        write(&fallback.join("intrin0.h"), "fallback_intrin0\n");
        let source = "#include <intrin.h>\n#include <intrin0.h>\n";
        for target in [
            "--target=x86_64-unknown-linux-gnu",
            "--target=x86_64-w64-windows-gnu",
        ] {
            let output = bcc(&[
                target,
                "-D_WIN32=1",
                "-nostdlibinc",
                "-idirafter",
                arg(&fallback),
                "-E",
                "-P",
                "--input",
                source,
            ]);
            clean(&output);
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(
                text.contains("fallback_intrin") && text.contains("fallback_intrin0"),
                "{target}: {text}"
            );
        }
        let undefined = bcc(&[msvc, "-U_WIN32", "-nostdlibinc", "-E", "--input", source]);
        assert!(
            stderr(&undefined).contains("which need -fms-extensions on this target"),
            "{}",
            stderr(&undefined)
        );
        // With the claim the header is Microsoft's intrinsics, which need
        // a C library (`<stdlib.h>`), not the error.
        let claimed = bcc(&[
            msvc,
            "-fms-extensions",
            "-nostdlibinc",
            "-E",
            "--input",
            "#include <intrin.h>\n",
        ]);
        assert!(
            !stderr(&claimed).contains("need -fms-extensions"),
            "{}",
            stderr(&claimed)
        );
    }

    /// Clang's target queries answer from the selected target, in any case
    /// and with Clang 23's aliases, under the Clang identities; GCC 14 has
    /// none of them.
    #[test]
    fn target_queries_name_the_selected_targets_components() {
        let source = "#ifdef __is_target_os\n#if \
                      __is_target_arch(x86_64)\narch_x86_64\n#endif\n#if \
                      __is_target_arch(AMD64)\narch_amd64\n#endif\n#if \
                      __is_target_arch(wasm32)\narch_wasm32\n#endif\n#if \
                      __is_target_vendor(pc)\nvendor_pc\n#endif\n#if \
                      __is_target_vendor(w64)\nvendor_w64\n#endif\n#if \
                      __is_target_vendor(unknown)\nvendor_unknown\n#endif\n#if \
                      __is_target_os(linux)\nos_linux\n#endif\n#if \
                      __is_target_os(Windows)\nos_windows\n#endif\n#if \
                      __is_target_os(win32)\nos_win32\n#endif\n#if \
                      __is_target_os(wasip1)\nos_wasip1\n#endif\n#if \
                      __is_target_os(unknown)\nos_unknown\n#endif\n#if \
                      __is_target_os(__linux__)\nos_underscored\n#endif\n#if \
                      __is_target_environment(gnu)\nenv_gnu\n#endif\n#if \
                      __is_target_environment(musl)\nenv_musl\n#endif\n#if \
                      __is_target_environment(msvc)\nenv_msvc\n#endif\n#if \
                      __is_target_environment(unknown)\nenv_unknown\n#endif\n#else\nnone\n#endif\n";
        // The pinned Clang's answers for each target.
        for (target, expected) in [
            (
                "x86_64-unknown-linux-gnu",
                "arch_x86_64 arch_amd64 vendor_unknown os_linux env_gnu",
            ),
            (
                "x86_64-unknown-linux-musl",
                "arch_x86_64 arch_amd64 vendor_unknown os_linux env_musl",
            ),
            (
                "x86_64-w64-windows-gnu",
                "arch_x86_64 arch_amd64 vendor_w64 os_windows os_win32 env_gnu",
            ),
            (
                "x86_64-pc-windows-msvc",
                "arch_x86_64 arch_amd64 vendor_pc os_windows os_win32 env_msvc",
            ),
            (
                "wasm32-wasip1",
                "arch_wasm32 vendor_unknown os_wasip1 env_unknown",
            ),
            (
                "wasm32-unknown-unknown",
                "arch_wasm32 vendor_unknown os_unknown env_unknown",
            ),
        ] {
            for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
                let output = bcc(&[
                    identity,
                    &format!("--target={target}"),
                    "-nostdlibinc",
                    "-E",
                    "-P",
                    "--input",
                    source,
                ]);
                clean(&output);
                let text = String::from_utf8_lossy(&output.stdout);
                let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let expected = if identity.ends_with("gcc") {
                    "none"
                } else {
                    expected
                };
                assert_eq!(words, expected, "{identity} {target}");
            }
        }
    }

    /// C99 §6.5.13p4, §6.5.14p4 and §6.5.15p4 leave these operands unevaluated,
    /// and GCC and Clang raise `-Wundef` only for the operands they evaluate,
    /// so the common `defined(X) && X < 1` stays quiet.
    #[test]
    fn wundef_reaches_only_evaluated_operands_of_an_if_expression() {
        let source = "\
#if defined(QUIET_A) && QUIET_A < 1
#endif
#if 0 && QUIET_B
#endif
#if 1 || QUIET_C
#endif
#if 1 ? 2 : QUIET_D
#endif
#if 0 ? QUIET_E : 2
#endif
#if (0 && (QUIET_F + 1)) || 1
#endif
#if 0 && (1 || QUIET_G)
#endif
#if 1 || (0 && QUIET_H)
#endif
#if 1
#elif QUIET_I
#endif
#if 0
#if QUIET_J
#endif
#endif
#if LOUD_A
#endif
#if 0 || LOUD_B
#endif
#if 1 && LOUD_C
#endif
#if 1 ? LOUD_D : 0
#endif
#if 0 ? 0 : LOUD_E
#endif
#if LOUD_F ? 1 : 2
#endif
#if LOUD_G && 1
#endif
";
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["-Wundef", "--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap();
        let text = stderr(&output);
        assert!(!text.contains("QUIET_"), "{text}");
        for name in ["A", "B", "C", "D", "E", "F", "G"] {
            assert!(text.contains(&format!("`LOUD_{name}`")), "{name}: {text}");
        }
    }

    /// A call through `<alloca.h>`'s declaration expands in a hosted GNU
    /// mode, as GCC 13 and Clang 23 expand it, until `-fno-builtin`,
    /// `-fno-builtin-alloca`, `-ffreestanding` or a strict ISO mode makes
    /// `alloca` an ordinary function again.
    #[test]
    fn declared_alloca_follows_the_builtin_options() {
        let directory = scratch("declared-alloca");
        let source = directory.join("alloca.c");
        write(
            &source,
            "void *alloca(__SIZE_TYPE__);\nvoid g(void *);\nvoid f(void) { g(alloca(7)); }\n",
        );
        let source = source.to_str().unwrap();
        for (flags, expands) in [
            (&["-std=gnu99"][..], true),
            (&["-std=gnu17"], true),
            (&["-std=c99"], false),
            (&["-std=gnu99", "-fno-builtin"], false),
            (&["-std=gnu99", "-fno-builtin-alloca"], false),
            (&["-std=gnu99", "-ffreestanding"], false),
        ] {
            let mut args = vec![source, "--emit=ir"];
            args.extend_from_slice(flags);
            let output = bcc(&args);
            clean(&output);
            let ir = String::from_utf8_lossy(&output.stdout);
            assert_eq!(ir.contains("dyn_alloca"), expands, "{flags:?}\n{ir}");
            assert_eq!(ir.contains("call @alloca"), !expands, "{flags:?}\n{ir}");
        }
    }
}
