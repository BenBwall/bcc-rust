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

    /// Exits with 0, or with the number of the first check that fails. A
    /// local register variable in each of the sixteen low registers holds
    /// its operand there, for each role (input, output, `+` and an output
    /// with a tied input) and for a 32-byte vector, a 16-byte one and a
    /// `double` (`%xmm14` and `%xmm15` but for the scalar, which the native
    /// back end refuses there); each template names the register, not the
    /// operand, so a value elsewhere gives a wrong sum.
    fn register_variable_program() -> String {
        let mut program = format!(
            "{TYPES}typedef long long v2q __attribute__((vector_size(16)));\n#define T \
             __attribute__((target(\"avx2\"), noinline))\nT static int same(v4q a, v4q b) {{ for \
             (int i = 0; i < 4; i++) if (a[i] != b[i]) return 0; return 1; }}\n"
        );
        let mut checks = String::new();
        for register in 0..16 {
            let r = register;
            writeln!(
                program,
                "T static v4q in{r}(v4q a) {{ register v4q x asm(\"ymm{r}\") = a; v4q y; __asm__ \
                 volatile(\"vmovdqu %%ymm{r}, %0\" : \"=x\"(y) : \"x\"(x)); return y; }}\nT \
                 static v4q out{r}(void) {{ register v4q x asm(\"ymm{r}\"); __asm__ \
                 volatile(\"vpcmpeqd %%ymm{r}, %%ymm{r}, %%ymm{r}\" : \"=x\"(x)); return x; }}\nT \
                 static v4q both{r}(v4q a) {{ register v4q x asm(\"ymm{r}\") = a; __asm__ \
                 volatile(\"vpaddq %%ymm{r}, %%ymm{r}, %%ymm{r}\" : \"+v\"(x)); return x; }}\nT \
                 static v4q tied{r}(v4q a) {{ register v4q x asm(\"ymm{r}\"); __asm__ \
                 volatile(\"vpaddq %%ymm{r}, %%ymm{r}, %%ymm{r}\" : \"=x\"(x) : \"0\"(a)); return \
                 x; }}\nT static v2q half{r}(v2q a) {{ register v2q x asm(\"xmm{r}\") = a; \
                 __asm__ volatile(\"vpaddq %%xmm{r}, %%xmm{r}, %%xmm{r}\" : \"+x\"(x)); return x; \
                 }}"
            )
            .unwrap();
            let base = 10 + 10 * r;
            writeln!(
                checks,
                "if (!same(in{r}(a), a)) return {};\nif (!same(out{r}(), ones)) return {};\nif \
                 (!same(both{r}(a), a + a)) return {};\nif (!same(tied{r}(a), a + a)) return \
                 {};\n{{ v2q h = half{r}(low); if (h[0] != 2 * low[0] || h[1] != 2 * low[1]) \
                 return {}; }}",
                base,
                base + 1,
                base + 2,
                base + 3,
                base + 4
            )
            .unwrap();
            // The variable as the input tied to an ordinary output puts the
            // output in its register too, as GCC does at -O2.
            writeln!(
                program,
                "T static v4q tiedin{r}(v4q a) {{ register v4q x asm(\"ymm{r}\") = a; v4q o; \
                 __asm__ volatile(\"vpaddq %%ymm{r}, %%ymm{r}, %%ymm{r}\" : \"=x\"(o) : \
                 \"0\"(x)); return o; }}"
            )
            .unwrap();
            writeln!(
                checks,
                "if (!same(tiedin{r}(a), a + a)) return {};",
                base + 6
            )
            .unwrap();
            if register < 14 {
                writeln!(
                    program,
                    "T static double scalar{r}(double a) {{ register double x asm(\"xmm{r}\") = \
                     a; __asm__ volatile(\"addsd %%xmm{r}, %%xmm{r}\" : \"+x\"(x)); return x; }}"
                )
                .unwrap();
                writeln!(
                    checks,
                    "if (scalar{r}({r}.5) != 2 * {r}.5) return {};",
                    base + 5
                )
                .unwrap();
            }
        }
        // A general register variable tied the same way.
        program.push_str(
            "T static long tiedgpr(long a) { register long x asm(\"rbx\") = a; long o; __asm__ \
             volatile(\"addq %%rbx, %%rbx\" : \"=r\"(o) : \"0\"(x)); return o; }\n",
        );
        checks.push_str("if (tiedgpr(21) != 42) return 9;\n");
        write!(
            program,
            "T int main(void) {{\nv4q a = {{0x1234567, -0x7654321, 0x11112222, -5}}, ones = {{-1, \
             -1, -1, -1}};\nv2q low = {{0x1234567, -0x7654321}};\n{checks}return 0;\n}}\n"
        )
        .unwrap();
        program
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
            (
                "avx2",
                std::arch::is_x86_feature_detected!("avx2"),
                register_variable_program(),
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

    /// A local register variable's register reaches LLVM as Clang's
    /// constraint, `{ymm3}`, `{zmm19}`, and `{xmm5}` with an `i128` passed
    /// as `<2 x i64>`, and the native back end loads the operand into it.
    #[test]
    fn register_variables_place_their_operands() {
        let source = format!(
            "{TYPES}typedef long long v2q \
             __attribute__((vector_size(16)));\n__attribute__((target(\"avx512f\"))) void f(v4q \
             *p, v8q *q, __int128 *r) {{ register v4q x asm(\"ymm3\") = *p; register v8q y \
             asm(\"zmm19\") = *q; register __int128 z asm(\"xmm5\") = *r; __asm__(\"op %0 %1 %2\" \
             : \"+x\"(x), \"+v\"(y), \"+x\"(z)); *p = x; *q = y; *r = z; }}\n"
        );
        let output = bcc(
            &source,
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let llvm = text(&output.stdout);
        assert!(llvm.contains("\"={ymm3},={zmm19},={xmm5},0,1,2,"), "{llvm}");
        assert!(llvm.contains("(<4 x i64> "), "{llvm}");
        assert!(llvm.contains("<2 x i64>"), "{llvm}");
        let native = format!(
            "{TYPES}__attribute__((target(\"avx2\"))) void f(v4q *p) {{ register v4q x \
             asm(\"ymm3\") = *p; __asm__(\"op %0\" : \"+x\"(x)); *p = x; }}\n"
        );
        let output = bcc(
            &native,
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
        assert!(listing.contains("op %ymm3"), "{listing}");
        assert!(listing.contains("vmovups\t%ymm3, ("), "{listing}");
    }

    /// What each compiler refuses of a local register variable in an SSE
    /// register, and what bcc refuses by name: a clobber of the variable's
    /// register (GCC, any width; Clang passes it on), a name narrower than
    /// the value (Clang's LLVM error; GCC takes the register), a register
    /// outside the operand's class, and `%xmm16`-`%xmm31` on the native
    /// back end.
    #[test]
    fn register_variable_conflicts_and_refusals() {
        let linux = "--target=x86_64-unknown-linux-gnu";
        let clobbered = format!(
            "{TYPES}__attribute__((target(\"avx2\"))) void f(v4q *p) {{ register v4q x \
             asm(\"ymm3\") = *p; __asm__(\"\" : \"+x\"(x) :: \"xmm3\"); *p = x; }}\n"
        );
        let output = bcc(
            &clobbered,
            &[linux, "--compiler-identity=gcc", "--emit=llvm"],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr)
                .contains("asm-specifier for variable conflicts with asm clobber list"),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(&clobbered, &[linux, "--emit=llvm"]);
        assert!(output.status.success(), "{}", text(&output.stderr));

        let narrow = format!(
            "{TYPES}__attribute__((target(\"avx2\"))) void f(v4q *p) {{ register v4q x \
             asm(\"xmm3\") = *p; __asm__(\"\" : \"+x\"(x)); *p = x; }}\n"
        );
        let output = bcc(&narrow, &[linux, "--emit=llvm"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains(
                "register 'XMM3' allocated for constraint '{xmm3}' does not match required type"
            ),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(&narrow, &[linux, "--compiler-identity=gcc", "--emit=llvm"]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stdout).contains("{ymm3}"),
            "{}",
            text(&output.stdout)
        );

        let refused = "not yet supported by lowering: an asm operand in this local register \
                       variable's register";
        for source in [
            format!(
                "{TYPES}__attribute__((target(\"avx2\"))) void f(v4q *p) {{ register v4q x \
                 asm(\"eax\") = *p; __asm__(\"\" : \"+x\"(x)); *p = x; }}\n"
            ),
            "void f(int *p) { register int x asm(\"xmm3\") = *p; __asm__(\"\" : \"+r\"(x)); *p = \
             x; }\n"
                .to_owned(),
        ] {
            let output = bcc(&source, &[linux, "--emit=llvm"]);
            assert_eq!(output.status.code(), Some(1), "{source}");
            assert!(
                text(&output.stderr).contains(refused),
                "{}",
                text(&output.stderr)
            );
        }
        let high = format!(
            "{TYPES}__attribute__((target(\"avx512f\"))) void f(v8q *p) {{ register v8q x \
             asm(\"zmm19\") = *p; __asm__(\"\" : \"+v\"(x)); *p = x; }}\n"
        );
        // The variable's register replaces the letter: `x` takes `%zmm19`
        // too, as in GCC and Clang, on LLVM's back end.
        let output = bcc(&high.replace("+v", "+x"), &[linux, "--emit=llvm"]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stdout).contains("{zmm19}"),
            "{}",
            text(&output.stdout)
        );
        let output = bcc(&high, &[linux, "--backend=native", "-S", "-o", "-"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains(
                "not yet supported by the native back end: inline assembly with an operand in a \
                 register variable in %xmm16-%xmm31"
            ),
            "{}",
            text(&output.stderr)
        );
    }

    /// An input tied to a `+` output, which is an input already, is each
    /// compiler's error, before any back end sees it (LLVM crashed on it).
    #[test]
    fn inputs_tied_to_update_operands_are_errors() {
        for source in [
            "void f(int *p, int *q) { __asm__ volatile(\"\" : \"+r\"(*p) : \"0\"(*q)); }\n",
            "typedef int v4 __attribute__((vector_size(16)));\nvoid f(v4 *p, v4 *q) { __asm__ \
             volatile(\"\" : \"+x\"(*p) : \"0\"(*q)); }\n",
            "typedef int v8 __attribute__((vector_size(32)));\n__attribute__((target(\"avx2\"))) \
             void f(v8 *p, v8 *q) { __asm__ volatile(\"\" : \"+x\"(*p) : \"0\"(*q)); }\n",
            "void f(int *p, int *q, int *r) { __asm__ volatile(\"add %1, %1\\n\\tmov %1, %0\" : \
             \"=r\"(*p), \"+r\"(*q) : \"1\"(*r)); }\n",
        ] {
            let number = if source.contains("\"1\"") { '1' } else { '0' };
            for (identity, message) in [
                (
                    "clang",
                    format!("invalid input constraint '{number}' in asm"),
                ),
                (
                    "gcc",
                    "inconsistent operand constraints in an 'asm'".to_owned(),
                ),
            ] {
                for back_end in ["--backend=llvm", "--backend=native"] {
                    let output = bcc(
                        source,
                        &[
                            "--target=x86_64-unknown-linux-gnu",
                            &format!("--compiler-identity={identity}"),
                            &format!("--diagnostic-format={identity}"),
                            back_end,
                            "-O2",
                            "-c",
                            "-o",
                            "-",
                        ],
                    );
                    assert_eq!(
                        output.status.code(),
                        Some(1),
                        "{source}: {}",
                        text(&output.stderr)
                    );
                    assert!(
                        text(&output.stderr).contains(&format!("error: {message}")),
                        "{source}: {}",
                        text(&output.stderr)
                    );
                }
            }
        }
    }

    /// Under `-masm=intel` the native back end refuses inline assembly by
    /// name: it writes operands in AT&T syntax, which an Intel template
    /// would read in the wrong order; the LLVM back end prints them in
    /// Intel syntax.
    #[test]
    fn native_refuses_intel_syntax_assembly() {
        let source = "int f(int x, int y) { __asm__(\"{subl %1, %0|sub %0, %1}\" : \"+r\"(x) : \
                      \"r\"(y)); return x; }\n";
        let output = bcc(
            source,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "-masm=intel",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains(
                "not yet supported by the native back end: inline assembly with -masm=intel"
            ),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(
            source,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "-masm=intel",
                "-S",
                "-o",
                "-",
            ],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stdout).contains("\tsub\teax, esi"),
            "{}",
            text(&output.stdout)
        );
    }

    /// GCC's errors for local register variables one statement puts in one
    /// register twice, from GCC's `gcc.dg/pr87600-2.c`: two outputs, an
    /// early-clobber output and an input, and one tied to another output.
    fn gcc_rejects_one_register_used_twice() {
        for (body, message) in [
            (
                "register long a asm(\"rax\"); register long b asm(\"rax\"); __asm__(\"\" : \
                 \"=r\"(a), \"=r\"(b)); return a;",
                "invalid hard register usage between output operands",
            ),
            (
                "register long a asm(\"rax\"); register long b asm(\"rax\"); __asm__(\"\" : \
                 \"=&r\"(a) : \"r\"(b)); return a;",
                "invalid hard register usage between earlyclobber operand and input operand",
            ),
            (
                "register long a asm(\"rax\"); register long b asm(\"rax\"); long c; __asm__(\"\" \
                 : \"=&r\"(a), \"=r\"(c) : \"1\"(b)); return a + c;",
                "invalid hard register usage between earlyclobber operand and input operand",
            ),
        ] {
            let source = format!("long f(void) {{ {body} }}\n");
            let output = bcc(
                &source,
                &[
                    "--target=x86_64-unknown-linux-gnu",
                    "--compiler-identity=gcc",
                    "--diagnostic-format=gcc",
                    "--emit=llvm",
                ],
            );
            assert_eq!(output.status.code(), Some(1), "{body}");
            assert!(
                text(&output.stderr).contains(&format!(": error: {message}")),
                "{body}: {}",
                text(&output.stderr)
            );
        }
        // The same register tied to itself is one variable's place.
        let same = "long f(long v) { register long a asm(\"rax\") = v; register long b \
                    asm(\"rax\"); __asm__(\"\" : \"=r\"(b) : \"0\"(a)); return b; }\n";
        let output = bcc(
            same,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "--compiler-identity=gcc",
                "--emit=llvm",
            ],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
    }

    /// Each identity's refusals of a register variable's register: Clang's
    /// LLVM refuses a name of another width than the value's register
    /// (`%ymm3` for a `double` or 16 bytes, `%zmm3` for 32 bytes); GCC
    /// holds a 16- or 32-byte value in `%xmm16`-`%xmm31` only with
    /// AVX-512VL. Each gives its compiler's words, as for a clobber of the
    /// variable's register.
    #[test]
    fn register_variables_keep_each_identitys_rules() {
        gcc_rejects_one_register_used_twice();
        let linux = "--target=x86_64-unknown-linux-gnu";
        for (declaration, name) in [
            ("double x asm(\"ymm3\") = *p", "YMM3"),
            ("v2q x asm(\"zmm3\") = *p", "ZMM3"),
            ("v4q x asm(\"zmm3\") = *p", "ZMM3"),
        ] {
            let ty = declaration.split(' ').next().unwrap();
            let source = format!(
                "{TYPES}typedef long long v2q \
                 __attribute__((vector_size(16)));\n__attribute__((target(\"avx512f\"))) void \
                 f({ty} *p) {{ register {declaration}; __asm__(\"\" : \"+v\"(x)); *p = x; }}\n"
            );
            let output = bcc(
                &source,
                &[linux, "--diagnostic-format=clang", "--emit=llvm"],
            );
            assert_eq!(output.status.code(), Some(1), "{declaration}");
            let lower = name.to_ascii_lowercase();
            assert!(
                text(&output.stderr).contains(&format!(
                    "error: register '{name}' allocated for constraint '{{{lower}}}' does not \
                     match required type"
                )),
                "{declaration}: {}",
                text(&output.stderr)
            );
            let output = bcc(&source, &[linux, "--compiler-identity=gcc", "--emit=llvm"]);
            assert!(
                output.status.success(),
                "{declaration}: {}",
                text(&output.stderr)
            );
        }
        let high = format!(
            "{TYPES}void f(v4q *p) {{ register v4q x asm(\"ymm19\") = *p; __asm__(\"\" : \
             \"+v\"(x)); *p = x; }}\n"
        );
        let gcc = [
            linux,
            "--compiler-identity=gcc",
            "--diagnostic-format=gcc",
            "-mavx512f",
            "--emit=llvm",
        ];
        let output = bcc(&high, &gcc);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr)
                .contains("error: register specified for 'x' isn't suitable for data type"),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(&high, &[&gcc[..], &["-mavx512vl"]].concat());
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stdout).contains("{ymm19}"),
            "{}",
            text(&output.stdout)
        );

        let clobbered = "void f(long *p) { register long x asm(\"rbx\") = *p; __asm__(\"\" : \
                         \"+r\"(x) :: \"rbx\"); *p = x; }\n";
        let output = bcc(
            clobbered,
            &[
                linux,
                "--compiler-identity=gcc",
                "--diagnostic-format=gcc",
                "--emit=llvm",
            ],
        );
        assert!(
            text(&output.stderr).contains(
                "error: 'asm' specifier for variable 'x' conflicts with 'asm' clobber list"
            ),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(
            clobbered,
            &[linux, "--diagnostic-format=clang", "--emit=llvm"],
        );
        assert!(
            text(&output.stderr).contains(
                "error: asm-specifier for input or output variable conflicts with asm clobber list"
            ),
            "{}",
            text(&output.stderr)
        );
    }

    /// A register variable in `%xmm16`-`%xmm31` as the input tied to an
    /// ordinary output puts the output there, on LLVM's back end, as GCC
    /// and Clang accept it; it runs where the host has AVX-512F. Two
    /// variables of different registers tied together are GCC's error, and
    /// refused by name under Clang's identity, whose compiler leaves the
    /// output's register unloaded.
    #[test]
    fn tied_register_variables_in_high_and_different_registers() {
        let high = "__attribute__((noinline)) float f(float s) { float o; register float x \
                    asm(\"xmm16\") = s; __asm__ volatile(\"vaddss %0, %0, %0\" : \"=v\"(o) : \
                    \"0\"(x)); return o; }\nint main(void) { return f(1.5f) == 3.0f ? 0 : 1; }\n";
        let linux = "--target=x86_64-unknown-linux-gnu";
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            let output = bcc(high, &[linux, identity, "-mavx512f", "--emit=llvm"]);
            assert!(
                output.status.success(),
                "{identity}: {}",
                text(&output.stderr)
            );
            assert!(
                text(&output.stdout).contains("\"={xmm16},0,"),
                "{}",
                text(&output.stdout)
            );
        }
        #[cfg(target_arch = "x86_64")]
        if let Some(target) = host()
            && std::arch::is_x86_feature_detected!("avx512f")
        {
            let executable = temporary("high.exe");
            let built = bcc(
                high,
                &[
                    target,
                    "-mavx512f",
                    "-O2",
                    "-o",
                    executable.to_str().unwrap(),
                ],
            );
            assert!(built.status.success(), "{}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0));
            std::fs::remove_file(executable).unwrap();
        } else {
            eprintln!("skipping the run: the host's processor lacks avx512f");
        }

        let different = format!(
            "{TYPES}__attribute__((target(\"avx2\"))) void f(v4q *p) {{ register v4q x \
             asm(\"ymm3\") = *p; register v4q y asm(\"ymm4\"); __asm__(\"\" : \"=x\"(y) : \
             \"0\"(x)); *p = y; }}\n"
        );
        let output = bcc(
            &different,
            &[
                linux,
                "--compiler-identity=gcc",
                "--diagnostic-format=gcc",
                "--emit=llvm",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains(
                "error: invalid hard register usage between output operand and matching \
                 constraint operand"
            ),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(&different, &[linux, "--emit=llvm"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr).contains(
                "not yet supported by lowering: an asm operand in this local register variable's \
                 register"
            ),
            "{}",
            text(&output.stderr)
        );
    }

    /// File-scope assembly in Intel syntax under `-masm=intel` reaches the
    /// assembler between `.intel_syntax noprefix` and `.att_syntax`, on the
    /// native back end as on LLVM's, and runs.
    #[test]
    fn native_file_scope_assembly_follows_masm_intel() {
        let source = "__asm__(\".text\\n.globl seven\\nseven:\\n\\tmov eax, 7\\n\\tret\");\nint \
                      seven(void);\nint main(void) { return seven() == 7 ? 0 : 1; }\n";
        let output = bcc(
            source,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "-masm=intel",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let listing = text(&output.stdout);
        let intel = listing
            .find(".intel_syntax noprefix")
            .unwrap_or_else(|| panic!("{listing}"));
        let mov = listing.find("mov eax, 7").unwrap();
        let att = listing[mov..].find(".att_syntax").map(|at| at + mov);
        assert!(intel < mov && att.is_some(), "{listing}");
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the host cannot run an x86-64 Linux program");
            return;
        }
        for back_end in ["--backend=native", "--backend=llvm"] {
            let executable = temporary("intel.exe");
            let built = bcc(
                source,
                &[
                    "--target=x86_64-unknown-linux-gnu",
                    "-masm=intel",
                    back_end,
                    "-o",
                    executable.to_str().unwrap(),
                ],
            );
            assert!(
                built.status.success(),
                "{back_end}: {}",
                text(&built.stderr)
            );
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{back_end}");
            std::fs::remove_file(executable).unwrap();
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
