//! 32- and 64-byte vector operands of GNU assembly statements (`x` and `v`
//! with `%ymm` and `%zmm` registers): the constraints LLVM receives, the
//! native back end's loads, stores and register names, the feature each
//! width needs in each compiler's words, Win64's saved registers, and
//! programs run on the host when its processor has the features, through
//! LLVM and the native back end. GCC manual, "Machine Constraints" (x86
//! family) and "x86 Operand Modifiers".

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        fmt::Write as _,
        path::PathBuf,
        process::{
            Command,
            Output,
        },
        sync::atomic::{
            AtomicU32,
            Ordering,
        },
    };

    use crate::native::run_native;

    const TYPES: &str = "typedef long long v4q __attribute__((vector_size(32)));\ntypedef long \
                         long v8q __attribute__((vector_size(64)));\n";

    /// LLVM receives Clang's constraints with the vector itself as the
    /// operand, `xm` as `x`, and the modifiers as `${N:x}`, `${N:t}` and
    /// `${N:g}`.
    #[test]
    fn llvm_receives_vector_operands_as_vectors() {
        let source = format!(
            "{TYPES}__attribute__((target(\"avx2\"))) v4q add(v4q a, v4q b) {{ v4q r; \
             __asm__(\"vpaddq %2, %1, %0\" : \"=x\"(r) : \"x\"(a), \"xm\"(b) : \"ymm1\"); return \
             r; }}\n__attribute__((target(\"avx512f\"))) void twice(v8q *p) {{ v8q a = *p; \
             __asm__(\"vpaddq %g0, %t0, %x0\" : \"+v\"(a) :: \"zmm16\", \"k1\"); *p = a; }}\n"
        );
        let output = bcc(
            &source,
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let llvm = text(&output.stdout);
        for expected in [
            "call <4 x i64> asm \"vpaddq $2, $1, $0\", \
             \"=x,x,x,~{dirflag},~{fpsr},~{flags},~{xmm1}\"(<4 x i64>",
            "call <8 x i64> asm \"vpaddq ${0:g}, ${0:t}, ${0:x}\", \
             \"=v,0,~{dirflag},~{fpsr},~{flags},~{xmm16},~{k1}\"(<8 x i64>",
        ] {
            assert!(llvm.contains(expected), "{expected}\n{llvm}");
        }
    }

    /// The native back end loads each vector input into its register with
    /// `vmovups`, names the register by the operand's width or modifier,
    /// stores each output, and then clears the upper halves.
    #[test]
    fn native_operands_name_their_registers() {
        let source = format!(
            "{TYPES}__attribute__((target(\"avx512f\"))) void f(v8q *p, v4q *q) {{ v8q a = *p; \
             v4q b = *q; __asm__(\"op %0 %g0 %t0 %x0 %1 %x1\" : \"+v\"(a) : \"x\"(b)); *p = a; \
             }}\n"
        );
        let output = bcc(
            &source,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let listing = text(&output.stdout);
        let template = listing
            .lines()
            .find(|line| line.trim_start().starts_with("op "))
            .unwrap_or_else(|| panic!("{listing}"));
        let names: Vec<&str> = template.split_whitespace().skip(1).collect();
        let [zmm, g, t, x, ymm, low] = names[..] else {
            panic!("{template}");
        };
        let number = zmm.trim_start_matches("%zmm");
        assert_eq!(
            [g, t, x],
            [
                format!("%zmm{number}").as_str(),
                format!("%ymm{number}").as_str(),
                format!("%xmm{number}").as_str()
            ],
            "{listing}"
        );
        assert_eq!(
            low,
            format!("%xmm{}", ymm.trim_start_matches("%ymm")),
            "{listing}"
        );
        let load = listing.find("vmovups\t(").unwrap();
        let statement = listing.find(template).unwrap();
        let store = listing.find(&format!("vmovups\t{zmm}, (")).unwrap();
        let clear = listing.find("vzeroupper").unwrap();
        assert!(
            load < statement && statement < store && store < clear,
            "{listing}"
        );
    }

    /// A 32-byte operand needs AVX and a 64-byte one AVX-512F in the
    /// function that holds the statement: GCC's identity calls the operand
    /// an impossible constraint, Clang's an invalid size for it, both
    /// errors; the `target` attribute or the command line's `-m` option
    /// provides the feature.
    #[test]
    fn each_width_needs_its_feature() {
        let wide = format!(
            "{TYPES}v4q f(v4q a) {{ v4q r; __asm__(\"\" : \"=x\"(r) : \"x\"(a)); return r; }}\n"
        );
        let output = bcc(&wide, &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"]);
        assert_eq!(output.status.code(), Some(1));
        // Clang reports a statement's first operand that does not fit.
        let clang = text(&output.stderr);
        assert!(
            clang.contains("error: invalid output size for constraint '=x'"),
            "{clang}"
        );
        assert_eq!(clang.matches("error:").count(), 1, "{clang}");
        let input = format!("{TYPES}void f(v4q a) {{ __asm__(\"\" :: \"x\"(a)); }}\n");
        let output = bcc(
            &input,
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains("error: invalid input size for constraint 'x'"),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(
            &wide,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "--compiler-identity=gcc",
                "--emit=llvm",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains("error: impossible constraint in 'asm'"),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(
            &wide,
            &["--target=x86_64-unknown-linux-gnu", "-mavx", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let widest = format!(
            "{TYPES}__attribute__((target(\"avx2\"))) void f(v8q *p) {{ v8q a = *p; __asm__(\"\" \
             : \"+v\"(a)); *p = a; }}\n"
        );
        let output = bcc(
            &widest,
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains("error: invalid output size for constraint '+v'"),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(
            &widest,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "-mavx512f",
                "--emit=llvm",
            ],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
    }

    /// A statement that leaves no register for its operand is refused by
    /// name: by LLVM's register allocator, as Clang's is, and by the native
    /// back end, which keeps no `%zmm16`-`%zmm31` for `v`.
    #[test]
    fn statements_without_a_free_register_are_refused() {
        let clobbers = (0..16)
            .map(|register| format!("\"zmm{register}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let source = format!(
            "{TYPES}__attribute__((target(\"avx512f\"))) void f(v8q *p) {{ v8q a = *p; \
             __asm__(\"\" : \"+x\"(a) :: {clobbers}); *p = a; }}\n"
        );
        let output = bcc(
            &source,
            &["--target=x86_64-unknown-linux-gnu", "-c", "-o", "-"],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains("inline assembly requires more registers than available"),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(
            &source,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains(
                "not yet supported by the native back end: inline assembly with more register \
                 operands than free registers"
            ),
            "{}",
            text(&output.stderr)
        );
    }

    /// On Win64 `%xmm6`-`%xmm15` are callee-saved in their low 128 bits
    /// only, so a statement whose `%ymm` operands land there saves and
    /// restores those halves (`movaps`), on both back ends.
    #[test]
    fn win64_saves_the_low_halves_of_the_registers_it_uses() {
        let clobbers = (0..6)
            .map(|register| format!("\"ymm{register}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let source = format!(
            "{TYPES}__attribute__((target(\"avx2\"))) void f(const v4q *a, const v4q *b, v4q *r) \
             {{ v4q x = *a, y = *b, z; __asm__(\"vpaddq %2, %1, %0\" : \"=x\"(z) : \"x\"(x), \
             \"x\"(y) : {clobbers}); *r = z; }}\n"
        );
        for back_end in ["--backend=llvm", "--backend=native"] {
            let output = bcc(
                &source,
                &[
                    "--target=x86_64-pc-windows-msvc",
                    back_end,
                    "-O2",
                    "-S",
                    "-o",
                    "-",
                ],
            );
            assert!(output.status.success(), "{}", text(&output.stderr));
            let listing = text(&output.stdout);
            let template = listing
                .lines()
                .find(|line| line.trim_start().starts_with("vpaddq"))
                .unwrap_or_else(|| panic!("{listing}"));
            for register in template
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter_map(|word| word.strip_prefix("ymm"))
            {
                let number: u32 = register.parse().unwrap();
                assert!(number >= 6, "{back_end}: {listing}");
                assert!(
                    listing.contains(&format!("%xmm{number}, ")),
                    "{back_end}: %xmm{number} is not saved\n{listing}"
                );
            }
        }
    }

    /// Exits with 0, or with the number of the first check that fails. Every
    /// function, `main` too, has the feature, so the vectors pass between
    /// them in registers of one width; the program runs only where the
    /// processor has it. The statements read and write `%ymm` registers through
    /// every operand form, and with every low register but one clobbered, the
    /// operand must take that one.
    fn avx2_program() -> String {
        let mut program = format!(
            "{TYPES}#define T __attribute__((target(\"avx2\"), noinline))\nT static v4q \
             value(long long base) {{ v4q v; for (int i = 0; i < 4; i++) v[i] = base * (i + 3) ^ \
             (base << i); return v; }}\nT static int same(v4q a, v4q b) {{ for (int i = 0; i < 4; \
             i++) if (a[i] != b[i]) return 0; return 1; }}\nT static v4q add(v4q a, v4q b) {{ v4q \
             r; __asm__(\"vpaddq %2, %1, %0\" : \"=x\"(r) : \"x\"(a), \"xm\"(b)); return r; }}\nT \
             static v4q sub(v4q a, v4q b) {{ __asm__(\"vpsubq %1, %0, %0\" : \"+x\"(a) : \
             \"v\"(b)); return a; }}\nT static v4q tied(v4q a, v4q b) {{ v4q r; __asm__(\"vpxor \
             %2, %0, %0\" : \"=v\"(r) : \"0\"(a), \"vm\"(b)); return r; }}\nT static v4q \
             early(v4q a, v4q b) {{ v4q r; __asm__(\"vpxor %0, %0, %0\\n\\tvpaddq %1, %0, \
             %0\\n\\tvpaddq %2, %0, %0\" : \"=&x\"(r) : \"x\"(a), \"x\"(b)); return r; }}\nT \
             static v4q low(v4q a, v4q b) {{ __asm__(\"vpaddq %x1, %x0, %x0\" : \"+x\"(a) : \
             \"x\"(b)); return a; }}\nT static v4q pressure(v4q a, v4q b) {{ v4q t0 = a + b; v4q \
             t1 = t0 * 3 + a; v4q t2 = t1 * 3 + b; v4q t3 = t2 * 3 + a; v4q t4 = t3 * 3 + b; v4q \
             t5 = t4 * 3 + a; v4q t6 = t5 * 3 + b; v4q t7 = t6 * 3 + a; __asm__(\"vpaddq %1, %0, \
             %0\" : \"+x\"(t7) : \"x\"(t3) : \"ymm0\", \"ymm1\", \"ymm2\", \"ymm3\"); return t0 ^ \
             t1 ^ t2 ^ t3 ^ t4 ^ t5 ^ t6 ^ t7; }}\n"
        );
        for free in 0..16 {
            let clobbers = (0..16)
                .filter(|&register| register != free)
                .map(|register| format!("\"ymm{register}\""))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                program,
                "T static v4q only{free}(v4q a) {{ __asm__(\"vpaddq %0, %0, %0\" : \"+x\"(a) :: \
                 {clobbers}); return a; }}"
            )
            .unwrap();
        }
        program.push_str(
            "T int main(void) {\nv4q a = value(0x1234567), b = value(-0x7654321), r;\nif \
             (!same(add(a, b), a + b)) return 1;\nif (!same(sub(a, b), a - b)) return 2;\nif \
             (!same(tied(a, b), a ^ b)) return 3;\nif (!same(early(a, b), a + b)) return 4;\nr = \
             a + b; r[2] = 0; r[3] = 0;\nif (!same(low(a, b), r)) return 5;\n{ v4q t0 = a + b; \
             v4q t1 = t0 * 3 + a; v4q t2 = t1 * 3 + b; v4q t3 = t2 * 3 + a; v4q t4 = t3 * 3 + b; \
             v4q t5 = t4 * 3 + a; v4q t6 = t5 * 3 + b; v4q t7 = t6 * 3 + a; if (!same(pressure(a, \
             b), t0 ^ t1 ^ t2 ^ t3 ^ t4 ^ t5 ^ t6 ^ (t7 + t3))) return 6; }\n",
        );
        for free in 0..16 {
            writeln!(
                program,
                "if (!same(only{free}(a), a + a)) return {};",
                10 + free
            )
            .unwrap();
        }
        program.push_str("return 0;\n}\n");
        program
    }

    /// The same for `%zmm` registers, with the `%t` and `%x` parts of one.
    fn avx512_program() -> String {
        format!(
            "{TYPES}#define T __attribute__((target(\"avx512f\"), noinline))\nT static v8q \
             value(long long base) {{ v8q v; for (int i = 0; i < 8; i++) v[i] = base * (i + 3) ^ \
             (base << i); return v; }}\nT static int same(v8q a, v8q b) {{ for (int i = 0; i < 8; \
             i++) if (a[i] != b[i]) return 0; return 1; }}\nT static void add(const v8q *a, const \
             v8q *b, v8q *r) {{ v8q x = *a, y = *b, z; __asm__(\"vpaddq %2, %1, %0\" : \"=v\"(z) \
             : \"v\"(x), \"vm\"(y) : \"zmm0\", \"zmm1\", \"k1\"); *r = z; }}\nT static void \
             tied(const v8q *a, const v8q *b, v8q *r) {{ v8q x = *a, y = *b, z; __asm__(\"vpxorq \
             %2, %0, %0\" : \"=x\"(z) : \"0\"(x), \"x\"(y)); *r = z; }}\nT static void half(const \
             v8q *a, const v8q *b, v8q *r) {{ v8q x = *a, y = *b; __asm__(\"vpaddq %t1, %t0, \
             %t0\" : \"+v\"(x) : \"v\"(y)); *r = x; }}\nT int main(void) {{\nv8q a = \
             value(0x1234567), b = value(-0x7654321), r, want;\nadd(&a, &b, &r); if (!same(r, a + \
             b)) return 1;\ntied(&a, &b, &r); if (!same(r, a ^ b)) return 2;\nhalf(&a, &b, &r); \
             want = a + b; for (int i = 4; i < 8; i++) want[i] = 0;\nif (!same(r, want)) return \
             3;\nreturn 0;\n}}\n"
        )
    }

    /// The programs run through LLVM at O0 and O2 and the native back end
    /// at O0 and O2, each where the host's processor has the features;
    /// otherwise the test says what it skipped.
    #[test]
    fn programs_run_on_both_back_ends() {
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        #[cfg(target_arch = "x86_64")]
        let features = [
            (
                "avx2",
                std::arch::is_x86_feature_detected!("avx2"),
                avx2_program(),
            ),
            (
                "avx512f",
                std::arch::is_x86_feature_detected!("avx512f"),
                avx512_program(),
            ),
        ];
        #[cfg(not(target_arch = "x86_64"))]
        let features: [(&str, bool, String); 0] = [];
        for (feature, present, program) in features {
            for flags in [
                &["--backend=llvm"][..],
                &["--backend=llvm", "-O2"][..],
                &["--backend=native"][..],
                &["--backend=native", "-O2"][..],
            ] {
                let executable = temporary("vectors.exe");
                let built = bcc(
                    &program,
                    &[&[target, "-o", executable.to_str().unwrap()][..], flags].concat(),
                );
                assert!(
                    built.status.success(),
                    "{feature} {flags:?}: {}",
                    text(&built.stderr)
                );
                if present {
                    let run = run_native(&mut Command::new(&executable)).unwrap();
                    assert_eq!(run.status.code(), Some(0), "{feature} {flags:?}");
                }
                std::fs::remove_file(executable).unwrap();
            }
            if !present {
                eprintln!("skipping: the host's processor lacks {feature}; compiled only");
            }
        }
    }

    /// The host target the programs run on, if any.
    fn host() -> Option<&'static str> {
        if !cfg!(target_arch = "x86_64") {
            return None;
        }
        if cfg!(all(windows, target_env = "gnu")) {
            Some("--target=x86_64-w64-windows-gnu")
        } else if cfg!(all(windows, target_env = "msvc")) {
            Some("--target=x86_64-pc-windows-msvc")
        } else if cfg!(all(target_os = "linux", target_env = "musl")) {
            Some("--target=x86_64-unknown-linux-musl")
        } else if cfg!(target_os = "linux") {
            Some("--target=x86_64-unknown-linux-gnu")
        } else {
            None
        }
    }

    fn bcc(source: &str, flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(flags)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap()
    }

    /// Output bytes as text, with Windows line ends made plain.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-inline-asm-vectors-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
