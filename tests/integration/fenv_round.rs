//! Constant rounding modes (`middle-end.md`, "Constant rounding modes"):
//! `#pragma STDC FENV_ROUND` under the Clang identities, with Clang 23's
//! diagnostics (it reads the pragma, macro-replacing its direction, and
//! reports every one it takes as not supported), and GCC's warning under
//! the GCC identity, which ignores it. In its scope lowering brackets each
//! rounding operation and the library calls Clang computes in the mode
//! with `get_rounding` and `set_rounding`; constants evaluated during
//! translation, floating constants included, round in the mode.
//!
//! The compile-only checks name their target and read no header, so they
//! run on every host; the programs run on Linux x86-64 only.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "CLI tests own process arguments, output and temporary files."
)]
mod tests {
    use std::process::{
        Command,
        Output,
    };

    fn bcc(flags: &[&str], source: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .arg("-std=c23")
            .args(flags)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    }

    const LINUX: &str = "--target=x86_64-unknown-linux-gnu";

    /// What `bcc` printed for a compilation that must succeed.
    fn stdout(flags: &[&str], source: &str) -> String {
        let output = bcc(flags, source);
        assert!(
            output.status.success(),
            "{flags:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    /// The body of function `name` in printed IR.
    fn function<'t>(text: &'t str, name: &str) -> &'t str {
        let start = text
            .find(&format!("function @{name}("))
            .unwrap_or_else(|| panic!("no {name} in {text}"));
        let rest = &text[start..];
        &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
    }

    /// The diagnostics' first lines with their places, `message @ line:column`.
    fn diagnostics(flags: &[&str], source: &str) -> Vec<String> {
        let output = bcc(flags, source);
        let stderr = String::from_utf8(output.stderr).unwrap();
        let mut found = Vec::new();
        let mut message = None;
        for line in stderr.lines() {
            if line.starts_with("warning: ") || line.starts_with("error: ") {
                message = Some(line.to_owned());
            } else if let Some(place) = line.trim_start().strip_prefix("--> ")
                && let Some(message) = message.take()
            {
                let place = place.rsplitn(3, ':').collect::<Vec<_>>();
                found.push(format!("{message} @ {}:{}", place[1], place[0]));
            }
        }
        found
    }

    #[test]
    fn diagnostics_match_clang_and_gcc() {
        let source = "#define D FE_UPWARD
#pragma STDC FENV_ROUND D
#pragma STDC FENV_ROUND
#pragma STDC FENV_ROUND FE_UPWARD extra
#pragma STDC FENV_ROUND 3
#pragma STDC FENV_ROUND fe_upward
#define FE_DOWNWARD 0x400
#pragma STDC FENV_ROUND FE_DOWNWARD
void f(double x) {
  {
#pragma STDC FENV_ROUND FE_UPWARD
#pragma STDC FENV_ROUND FE_TOWARDZERO
  }
  x += 1;
#pragma STDC FENV_ROUND FE_UPWARD
}
#pragma STDC FENV_ROUND FE_TONEARESTFROMZERO
";
        // Clang 23.1.5 (`clang -std=c23 -fsyntax-only`) gives these, at
        // these places, and the misplaced pragma's error; bcc refuses
        // `FE_TONEARESTFROMZERO`, which Clang takes.
        let unsupported = "warning: pragma STDC FENV_ROUND is not supported [-Wunknown-pragmas]";
        let identifier =
            "warning: expected identifier in '#pragma FENV_ROUND' - ignored [-Wignored-pragmas]";
        assert_eq!(
            diagnostics(&[LINUX, "-fsyntax-only"], source),
            [
                format!("{unsupported} @ 2:26"),
                format!("{identifier} @ 3:24"),
                "warning: extra tokens at end of '#pragma STDC FENV_ROUND' - ignored \
                 [-Wignored-pragmas] @ 4:35"
                    .to_owned(),
                format!("{identifier} @ 5:25"),
                "warning: invalid or unsupported rounding mode in '#pragma STDC FENV_ROUND' - \
                 ignored [-Wignored-pragmas] @ 6:25"
                    .to_owned(),
                // glibc's `<fenv.h>` defines the directions as numbers, so
                // a program that includes it gets no constant mode.
                format!("{identifier} @ 8:25"),
                format!("{unsupported} @ 11:34"),
                format!("{unsupported} @ 12:38"),
                format!("{unsupported} @ 15:34"),
                format!("{unsupported} @ 17:45"),
                "error: rounding to nearest with ties away from zero is not supported @ 17:25"
                    .to_owned(),
                "error: '#pragma STDC FENV_ROUND' can only appear at file scope or at the start \
                 of a compound statement @ 15:34"
                    .to_owned(),
            ]
        );
        // `-Wno-unknown-pragmas` and `-Wno-ignored-pragmas` quiet them, and
        // Clang's `-Wno-pragmas` both.
        let quiet = diagnostics(&[LINUX, "-fsyntax-only", "-Wno-pragmas"], source);
        assert!(quiet.iter().all(|d| d.starts_with("error")), "{quiet:?}");
        // GCC 14 ignores the pragma with its warning, wherever it stands.
        let gcc = diagnostics(
            &[LINUX, "--compiler-identity=gcc", "-Wall", "-fsyntax-only"],
            source,
        );
        assert_eq!(gcc.len(), 10, "{gcc:?}");
        assert!(
            gcc.iter()
                .all(|d| d.starts_with("warning: ignoring '#pragma STDC FENV_ROUND'")),
            "{gcc:?}"
        );
    }

    const OPERATIONS: &str = "double rint(double), sqrt(double), fma(double, double, double);
#pragma STDC FENV_ROUND FE_UPWARD
double product(double a, double b) { return a * b; }
#pragma STDC FENV_ROUND FE_DYNAMIC
float conversions(double d, long l, float *o) {
#pragma STDC FENV_ROUND FE_DOWNWARD
  *o = l;
  return d;
}
int untouched(double a, double b) {
#pragma STDC FENV_ROUND FE_TOWARDZERO
  return (a < b) + (int) a;
}
double nested(double a, double b) {
#pragma STDC FENV_ROUND FE_UPWARD
  double r = a + b;
  {
#pragma STDC FENV_ROUND FE_DYNAMIC
    r += a;
  }
  {
#pragma STDC FENV_ROUND FE_TONEAREST
    r += b;
  }
  return r;
}
double calls(double d) {
#pragma STDC FENV_ROUND FE_DOWNWARD
  return rint(d) + sqrt(d) + fma(d, d, d) + __builtin_rint(d);
}
double outside(double a, double b) { return a / b; }
";

    /// How many brackets installing `mode` `body` has.
    fn brackets(body: &str, mode: u8) -> usize {
        body.matches(&format!("= iconst.i32 {mode}\n    set_rounding"))
            .count()
    }

    /// Whether the first call of `name` in `body` runs right after a
    /// `set_rounding` of a constant mode.
    fn bracketed_call(body: &str, name: &str) -> bool {
        let lines = body.lines().collect::<Vec<_>>();
        let call = lines
            .iter()
            .position(|line| line.contains(&format!("call @{name}(")))
            .unwrap_or_else(|| panic!("no call of {name}: {body}"));
        lines[call - 1].trim_start().starts_with("set_rounding")
            && lines[call - 2].contains("= iconst.i32")
    }

    #[test]
    fn rounding_operations_and_clangs_calls_run_bracketed() {
        let text = stdout(&[LINUX, "-w", "--emit=ir"], OPERATIONS);
        // Each bracket reads the dynamic mode, installs the constant one,
        // runs the operation and installs the dynamic mode again.
        let product = function(&text, "product");
        assert!(
            product.contains(
                "    v2 = get_rounding\n    v3 = iconst.i32 2\n    set_rounding v3\n    v4 = \
                 fmul.f64 v0, v1\n    set_rounding v2\n"
            ),
            "{text}"
        );
        let conversions = function(&text, "conversions");
        assert_eq!(brackets(conversions, 3), 2, "{text}");
        assert!(conversions.contains("sitofp") && conversions.contains("fptrunc"));
        // A comparison and a conversion to an integer do not round.
        assert!(
            !function(&text, "untouched").contains("set_rounding"),
            "{text}"
        );
        // `FE_DYNAMIC` ends the bracketing for its block; `FE_TONEAREST`
        // brackets in its mode, which the dynamic one need not be.
        assert_eq!(brackets(function(&text, "nested"), 2), 1, "{text}");
        assert_eq!(brackets(function(&text, "nested"), 1), 1, "{text}");
        assert_eq!(function(&text, "nested").matches("get_rounding").count(), 2);
        // `rint`, `fma` and `__builtin_rint` are Clang's constrained
        // intrinsics; `sqrt`, which sets `errno`, is a plain call to it.
        let calls = function(&text, "calls");
        assert_eq!(brackets(calls, 3), 3 + 3, "{text}");
        assert!(
            !bracketed_call(calls, "sqrt") && bracketed_call(calls, "rint"),
            "{calls}"
        );
        assert!(
            !function(&text, "outside").contains("set_rounding"),
            "{text}"
        );
        // Under `-fno-math-errno` Clang computes `sqrt` in the mode too, and
        // `-fno-builtin` leaves `rint` the program's own; `__builtin_rint`
        // stays the builtin.
        let quiet = stdout(&[LINUX, "-w", "--emit=ir", "-fno-math-errno"], OPERATIONS);
        assert_eq!(brackets(function(&quiet, "calls"), 3), 4 + 3, "{quiet}");
        let own = stdout(&[LINUX, "-w", "--emit=ir", "-fno-builtin"], OPERATIONS);
        assert_eq!(brackets(function(&own, "calls"), 3), 1 + 3, "{own}");
        // GCC ignores the pragma.
        let gcc = stdout(
            &[LINUX, "-w", "--emit=ir", "--compiler-identity=gcc"],
            OPERATIONS,
        );
        assert!(!gcc.contains("set_rounding"), "{gcc}");
        // LLVM installs the mode as bcc's IR does; Clang marks the operation
        // `round.upward` and installs nothing.
        let llvm = stdout(&[LINUX, "-w", "--emit=llvm"], OPERATIONS);
        assert!(
            llvm.contains("call void @llvm.set.rounding(i32 2)"),
            "{llvm}"
        );
    }

    /// Constants evaluated during translation round in the constant mode:
    /// a static initializer, a floating constant, and an array bound in a
    /// function, which is evaluated at run time as under `FENV_ACCESS`.
    #[test]
    fn translation_time_constants_round_in_the_constant_mode() {
        let source = "#pragma STDC FENV_ROUND FE_UPWARD
double third = 1.0 / 3.0;
double tenth = 0.1;
float huge = 1e39f;
#pragma STDC FENV_ROUND FE_DOWNWARD
double low = 0.1;
long double wide = 0.1L;
double literal(void) { return 0.1; }
int bound(void) {
#pragma STDC FENV_ROUND FE_UPWARD
  int a[(int) (1.0 - 0x1p-54) + 1];
  return sizeof a;
}
#pragma STDC FENV_ROUND FE_TOWARDZERO
float zeroward = 1e39f;
#pragma STDC FENV_ROUND FE_DOWNWARD
float narrowed = 2.0 / 3.0;
struct { float x; } member = { 2.0 / 3.0 };
#pragma STDC FENV_ROUND FE_UPWARD
float integer = 16777217;
float cast = (float) 16777217;
double big = 0x7fffffffffffffffLL;
";
        let text = stdout(&[LINUX, "-w", "--emit=ir"], source);
        for expected in [
            // 1/3 upward; 0.1 to nearest is above it already.
            "@third external size 8, align 8 = bytes \"565555555555d53f\"",
            "@tenth external size 8, align 8 = bytes \"9a9999999999b93f\"",
            // Upward an overflow is infinity, toward zero the largest float.
            "@huge external size 4, align 4 = bytes \"0000807f\"",
            "@zeroward external size 4, align 4 = bytes \"ffff7f7f\"",
            // 0.1 downward.
            "@low external size 8, align 8 = bytes \"999999999999b93f\"",
            "@wide external size 16, align 16 = bytes \"cccccccccccccccc fb3f 000000000000\"",
            // An implicit conversion of a static initializer rounds in the
            // mode too (Clang 23's values).
            "@narrowed external size 4, align 4 = bytes \"aaaa2a3f\"",
            "@member external size 4, align 4 = bytes \"aaaa2a3f\"",
            "@integer external size 4, align 4 = bytes \"0100804b\"",
            "@cast external size 4, align 4 = bytes \"0100804b\"",
            "@big external size 8, align 8 = bytes \"000000000000e043\"",
        ] {
            let expected = expected.replace(' ', "");
            assert!(
                text.replace(' ', "").contains(&expected),
                "{expected}: {text}"
            );
        }
        assert!(
            function(&text, "literal").contains("fconst.f64 0x3FB9999999999999"),
            "{text}"
        );
        let bound = function(&text, "bound");
        assert!(
            bound.contains("dyn_alloca") && bound.contains("set_rounding"),
            "{text}"
        );
        // A `__float128` value rounds during translation in software that
        // computes to nearest only: refused by name, not folded wrongly.
        let output = bcc(
            &[LINUX, "-w", "-fsyntax-only"],
            "#pragma STDC FENV_ROUND FE_UPWARD\n__float128 q = (__float128) 1 / 3;\n",
        );
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(
                "bcc cannot evaluate this constant in the rounding mode '#pragma STDC FENV_ROUND' \
                 sets"
            ),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        // An exact `double` one folds; every `__float128` operation is
        // refused, since its library keeps no flags to tell an exact one.
        let exact = stdout(
            &[LINUX, "-w", "--emit=ir"],
            "#pragma STDC FENV_ROUND FE_UPWARD\ndouble q = 1.0 / 4;\n",
        );
        assert!(
            exact.contains("@q external size 8, align 8 = bytes \"000000000000d03f\""),
            "{exact}"
        );
    }

    #[test]
    fn webassembly_refuses_a_constant_mode_by_name() {
        let refused = bcc(
            &["--target=wasm32-unknown-unknown", "-w", "-S", "-o", "-"],
            "double f(double a, double b) {\n#pragma STDC FENV_ROUND FE_UPWARD\n  return a / \
             b;\n}\n",
        );
        assert!(!refused.status.success());
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains(
                "a constant rounding mode other than to nearest (#pragma STDC FENV_ROUND); \
                 WebAssembly rounds to nearest only"
            ),
            "{}",
            String::from_utf8_lossy(&refused.stderr)
        );
        let nearest = bcc(
            &["--target=wasm32-unknown-unknown", "-w", "-S", "-o", "-"],
            "double f(double a, double b) {\n#pragma STDC FENV_ROUND FE_TONEAREST\n  return a / \
             b;\n}\n",
        );
        assert!(
            nearest.status.success(),
            "{}",
            String::from_utf8_lossy(&nearest.stderr)
        );
    }

    /// Every arm: the interpreter with and without bcc's optimizer, LLVM
    /// at `-O0` and `-O2` with and without it, and the native back end with
    /// and without it.
    const ARMS: [&[&str]; 7] = [
        &["--interpret"],
        &["--interpret", "--opt=bcc"],
        &["--backend", "llvm", "--opt=none", "--llvm-opt=O0"],
        &["--backend", "llvm", "--opt=bcc", "--llvm-opt=O2"],
        &["--backend", "llvm", "--opt=none", "--llvm-opt=O2"],
        &["--backend", "native", "--opt=none"],
        &["--backend", "native", "--opt=bcc"],
    ];

    /// The constant modes at run time, with glibc's `<fenv.h>` values
    /// spelled out (the header's macros would make the pragma one Clang
    /// ignores): each direction, `FE_DYNAMIC` inside a constant scope, what
    /// `fegetround` and `FLT_ROUNDS` read inside one (the dynamic mode, C23
    /// §7.6.2p4), `rint`, `long double`, a `break` out of a scope, and the
    /// dynamic mode the program set restored after every bracket.
    const PROGRAM: &str = r#"int printf(const char *, ...);
int fesetround(int);
int fegetround(void);
double rint(double);
__attribute__((noinline)) double up(double a, double b) {
#pragma STDC FENV_ROUND FE_UPWARD
  return a / b;
}
__attribute__((noinline)) double down(double a, double b) {
#pragma STDC FENV_ROUND FE_DOWNWARD
  return a / b;
}
__attribute__((noinline)) float zeroward(double a) {
#pragma STDC FENV_ROUND FE_TOWARDZERO
  return a;
}
__attribute__((noinline)) double dynamic(double a, double b) {
#pragma STDC FENV_ROUND FE_DOWNWARD
  {
#pragma STDC FENV_ROUND FE_DYNAMIC
    return a / b;
  }
}
__attribute__((noinline)) int inside(void) {
#pragma STDC FENV_ROUND FE_UPWARD
  return fegetround() + __builtin_flt_rounds() * 100;
}
__attribute__((noinline)) double rounded(double x) {
#pragma STDC FENV_ROUND FE_UPWARD
  return rint(x);
}
__attribute__((noinline)) long double wide(long double a, long double b) {
#pragma STDC FENV_ROUND FE_UPWARD
  return a / b;
}
__attribute__((noinline)) double loop(double a, int n) {
  double s = 0;
  for (int i = 0; i < n; i++) {
#pragma STDC FENV_ROUND FE_DOWNWARD
    s += a / 3;
    if (i == 2)
      break;
  }
  return s;
}
double literal(void) {
#pragma STDC FENV_ROUND FE_DOWNWARD
  return 0.1;
}
int main(void) {
  volatile double one = 1, three = 3;
  printf("%a %a %a %a\n", up(one, three), down(one, three), (double) zeroward(0.1),
         dynamic(one, three));
  printf("%d %d\n", inside(), fegetround());
  printf("%a %a\n", rounded(1.5), rounded(2.25));
  printf("%La\n", wide(1, 3));
  printf("%a %d\n", loop(one, 10), fegetround());
  fesetround(0x400);
  printf("%a %d %d\n", dynamic(one, three), inside(), fegetround());
  fesetround(0);
  printf("%a\n", literal());
  return 0;
}
"#;

    #[test]
    fn every_arm_runs_in_the_constant_mode() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let expected = "0x1.5555555555556p-2 0x1.5555555555555p-2 0x1.999998p-4 \
                        0x1.5555555555555p-2\n100 0\n0x1p+1 \
                        0x1.8p+1\n0xa.aaaaaaaaaaaaaabp-5\n0x1.fffffffffffffp-1 \
                        0\n0x1.5555555555555p-2 1324 1024\n0x1.9999999999999p-4\n";
        for (index, arm) in ARMS.iter().enumerate() {
            let path =
                std::env::temp_dir().join(format!("fenv-round-{}-{index}", std::process::id()));
            let mut arguments = vec![LINUX, "-w"];
            arguments.extend_from_slice(arm);
            let interpret = arm.contains(&"--interpret");
            if !interpret {
                arguments.extend(["-o", path.to_str().unwrap(), "-lm"]);
            }
            let output = bcc(&arguments, PROGRAM);
            assert!(
                output.status.success(),
                "{arguments:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let printed = if interpret {
                output.stdout
            } else {
                let run = Command::new(&path).output().unwrap();
                std::fs::remove_file(&path).unwrap();
                run.stdout
            };
            assert_eq!(
                String::from_utf8(printed).unwrap(),
                expected,
                "{arguments:?}"
            );
        }
    }

    /// What the program reads in a constant mode's scope is the dynamic
    /// environment: `fegetround` (C23 §7.6.5.2p3), `FLT_ROUNDS` (Clang's
    /// `__builtin_flt_rounds`, which Clang 23 also reads the dynamic mode
    /// with; GCC's constant 1) and the flags the bracketed operations
    /// raise. `FENV_ACCESS` and `-frounding-math` change none of it, and
    /// GCC's identity ignores the pragma: `1.0 / 3.0` is evaluated in the
    /// dynamic mode there.
    const READS: &str = r#"#include <float.h>
int printf(const char *, ...);
int fesetround(int);
int fegetround(void);
int feclearexcept(int);
int fetestexcept(int);
#ifdef ACCESS
#pragma STDC FENV_ACCESS ON
#endif
__attribute__((noinline)) double third(void) {
#pragma STDC FENV_ROUND FE_UPWARD
  return 1.0 / 3.0;
}
__attribute__((noinline)) int rounds(void) {
#pragma STDC FENV_ROUND FE_UPWARD
  return FLT_ROUNDS;
}
int main(void) {
  feclearexcept(0x3d);
  double t = third();
  printf("%a %x %d %d\n", t, fetestexcept(0x3d), fegetround(), rounds());
  fesetround(0xc00);
  feclearexcept(0x3d);
  t = third();
  printf("%a %x %d %d\n", t, fetestexcept(0x3d), fegetround(), rounds());
  fesetround(0);
  return 0;
}
"#;

    #[test]
    fn the_program_reads_the_dynamic_environment_in_a_constant_scope() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        for (identity, expected) in [
            (
                "--compiler-identity=clang",
                "0x1.5555555555556p-2 20 0 1\n0x1.5555555555556p-2 20 3072 0\n",
            ),
            (
                "--compiler-identity=gcc",
                "0x1.5555555555555p-2 20 0 1\n0x1.5555555555555p-2 20 3072 1\n",
            ),
        ] {
            for access in ["-DACCESS", "-frounding-math"] {
                for (index, arm) in ARMS.iter().enumerate() {
                    let path = std::env::temp_dir().join(format!(
                        "fenv-round-reads-{}-{}-{access}-{index}",
                        std::process::id(),
                        &identity[20..],
                    ));
                    let mut arguments = vec![LINUX, "-w", identity, access];
                    arguments.extend_from_slice(arm);
                    let interpret = arm.contains(&"--interpret");
                    if !interpret {
                        arguments.extend(["-o", path.to_str().unwrap(), "-lm"]);
                    }
                    let output = bcc(&arguments, READS);
                    assert!(
                        output.status.success(),
                        "{arguments:?}: {}",
                        String::from_utf8_lossy(&output.stderr)
                    );
                    let printed = if interpret {
                        output.stdout
                    } else {
                        let run = Command::new(&path).output().unwrap();
                        std::fs::remove_file(&path).unwrap();
                        run.stdout
                    };
                    assert_eq!(
                        String::from_utf8(printed).unwrap(),
                        expected,
                        "{arguments:?}"
                    );
                }
            }
        }
    }
}
