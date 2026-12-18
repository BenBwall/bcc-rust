//! Constant rounding modes (`middle-end.md`, "Constant rounding modes"):
//! `#pragma STDC FENV_ROUND` under the Clang identities, with Clang 23's
//! diagnostics (it reads the pragma, macro-replacing its direction, and
//! reports every one it takes as not supported), and GCC's warning under
//! the GCC identity, which ignores it. In its scope lowering brackets each
//! rounding operation and the library calls Clang computes in the mode
//! with `save_rounding`, `set_rounding` and `restore_rounding`; constants
//! evaluated during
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
        // these places and in this order, and the misplaced pragma's error;
        // bcc refuses `FE_TONEARESTFROMZERO`, which Clang takes.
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
                "error: '#pragma STDC FENV_ROUND' can only appear at file scope or at the start \
                 of a compound statement @ 15:34"
                    .to_owned(),
                // One pragma's two diagnostics, in the order it reported
                // them.
                format!("{unsupported} @ 17:45"),
                "error: rounding to nearest with ties away from zero is not supported @ 17:25"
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
double _Complex complex_product(double _Complex a, double _Complex b) {
#pragma STDC FENV_ROUND FE_DOWNWARD
  return a * b / b;
}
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
                "    v2 = save_rounding\n    v3 = iconst.i32 2\n    set_rounding v3\n    v4 = \
                 fmul.f64 v0, v1\n    restore_rounding v2\n"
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
        assert_eq!(
            function(&text, "nested").matches("save_rounding").count(),
            2
        );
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
        // Complex `*` and `/` call libgcc's routines, which compute in the
        // mode installed.
        let complex = function(&text, "complex_product");
        assert!(
            bracketed_call(complex, "__muldc3") && bracketed_call(complex, "__divdc3"),
            "{complex}"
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
    const ARMS: [&[&str]; 8] = [
        &["--interpret"],
        &["--interpret", "--opt=bcc"],
        &["--backend", "llvm", "--opt=none", "--llvm-opt=O0"],
        &["--backend", "llvm", "--opt=bcc", "--llvm-opt=O2"],
        &["--backend", "llvm", "--opt=none", "--llvm-opt=O2"],
        &[
            "--backend",
            "llvm",
            "--opt=none",
            "--llvm-opt=O2",
            "--llvm-codegen-only",
        ],
        &["--backend", "native", "--opt=none"],
        &["--backend", "native", "--opt=bcc"],
    ];

    /// What `source` prints on each arm `arms` keeps, under `flags`, with
    /// the arm's arguments.
    fn run_arms(
        flags: &[&str],
        source: &str,
        arms: impl Fn(&[&str]) -> bool,
    ) -> Vec<(String, String)> {
        static PROGRAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let mut printed = Vec::new();
        for arm in ARMS.iter().filter(|arm| arms(arm)) {
            let index = PROGRAMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("fenv-round-arm-{}-{index}", std::process::id()));
            let mut arguments = vec![LINUX, "-w"];
            arguments.extend_from_slice(flags);
            arguments.extend_from_slice(arm);
            let interpret = arm.contains(&"--interpret");
            if !interpret {
                arguments.extend(["-o", path.to_str().unwrap(), "-lm"]);
            }
            let output = bcc(&arguments, source);
            assert!(
                output.status.success(),
                "{arguments:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = if interpret {
                output.stdout
            } else {
                let run = Command::new(&path).output().unwrap();
                std::fs::remove_file(&path).unwrap();
                run.stdout
            };
            printed.push((format!("{arguments:?}"), String::from_utf8(stdout).unwrap()));
        }
        printed
    }

    /// Whether every arm `arms` keeps printed `expected`.
    fn assert_arms(flags: &[&str], source: &str, arms: impl Fn(&[&str]) -> bool, expected: &str) {
        for (what, printed) in run_arms(flags, source, arms) {
            assert_eq!(printed, expected, "{what}");
        }
    }

    const fn every(_: &[&str]) -> bool {
        true
    }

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

    /// Complex `*` and `/` in a constant mode's scope: libgcc's `__muldc3`
    /// and `__divdc3` run with the mode installed (they ran in the dynamic
    /// mode), and give what they give called after `fesetround` (glibc
    /// 2.43, GCC 13's libgcc). The interpreter computes them only to
    /// nearest and refuses them by name in another mode.
    const COMPLEX: &str = r#"int printf(const char *, ...);
__attribute__((noinline)) double _Complex product(double _Complex a, double _Complex b) {
#pragma STDC FENV_ROUND FE_UPWARD
  return a * b;
}
__attribute__((noinline)) double _Complex quotient(double _Complex a, double _Complex b) {
#pragma STDC FENV_ROUND FE_DOWNWARD
  return a / b;
}
int main(void) {
  volatile double p = 0.1, q = 0.3, r = 1.0 / 3, s = 0.7;
  double _Complex x = __builtin_complex(p, q), y = __builtin_complex(r, s);
  double _Complex m = product(x, y), d = quotient(x, y);
  printf("%a %a %a %a\n", __real__ m, __imag__ m, __real__ d, __imag__ d);
  return 0;
}
"#;

    #[test]
    fn complex_products_and_quotients_run_in_the_constant_mode() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        assert_arms(
            &[],
            COMPLEX,
            |arm| !arm.contains(&"--interpret"),
            "-0x1.69d0369d0369cp-3 0x1.5c28f5c28f5c3p-3 0x1.9e8571182212p-2 0x1.98d7c7375d37fp-5\n",
        );
        let refused = bcc(&[LINUX, "-w", "--interpret"], COMPLEX);
        assert!(
            String::from_utf8_lossy(&refused.stderr)
                .contains("rounding mode other than to nearest"),
            "{}",
            String::from_utf8_lossy(&refused.stderr)
        );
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

    /// A math function reads the rounding mode and raises flags, so where
    /// the environment is observable none is moved out of its bracket or
    /// removed when unused, on LLVM either, which a `memory(none)`
    /// declaration under `-fno-math-errno` would let it do; with
    /// `FENV_ACCESS` alone as with a constant mode.
    #[test]
    fn math_calls_stay_where_the_environment_is_observable() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let branch = "#include <fenv.h>\n#include <math.h>\n#include <stdio.h>\n#undef \
                      FE_UPWARD\n#pragma STDC FENV_ACCESS ON\nvolatile int flag;\nvolatile double \
                      x = 0.25;\nvoid f(double v) {\n#pragma STDC FENV_ROUND FE_UPWARD\n  long a \
                      = lrint(v);\n  if (flag) puts(\"side\");\n  printf(\"%ld %d\\n\", a, \
                      fegetround());\n}\nint main(void) { fesetround(FE_DOWNWARD); f(x); return \
                      0; }\n";
        assert_arms(&["-fno-math-errno"], branch, every, "1 1024\n");
        for scope in ["#pragma STDC FENV_ROUND FE_UPWARD", ""] {
            let unused = format!(
                "#include <fenv.h>\n#include <math.h>\n#include <stdio.h>\n#undef \
                 FE_UPWARD\n#pragma STDC FENV_ACCESS ON\nvolatile double x = 0.3;\nvoid f(double \
                 v) {{\n{scope}\n  feclearexcept(FE_ALL_EXCEPT);\n  (void) lrint(v);\n  (void) \
                 llrint(v);\n  printf(\"%d\\n\", !!fetestexcept(FE_INEXACT));\n}}\nint main(void) \
                 {{ f(x); return 0; }}\n"
            );
            assert_arms(&["-fno-math-errno"], &unused, every, "1\n");
        }
        // The declaration loses `memory(none)` there, and keeps it elsewhere.
        let llvm = stdout(
            &[LINUX, "-w", "-fno-math-errno", "--emit=llvm"],
            "double sqrt(double);\ndouble f(double x) { return sqrt(x); }\n",
        );
        assert!(llvm.contains("memory(none)"), "{llvm}");
        let llvm = stdout(
            &[LINUX, "-w", "-fno-math-errno", "--emit=llvm"],
            "double sqrt(double);\n#pragma STDC FENV_ACCESS ON\ndouble f(double x) { return \
             sqrt(x); }\n",
        );
        assert!(!llvm.contains("memory(none)"), "{llvm}");
    }

    /// Only the C library's function is computed in the constant mode: a
    /// declaration whose `__asm__` label names the program's own function
    /// calls that one in the dynamic mode, as Clang 23 calls `@own`, and a
    /// `longjmp` out of it leaves the dynamic mode installed.
    #[test]
    fn the_programs_own_functions_run_in_the_dynamic_mode() {
        let source = "double own(double v) { return v; }\nextern double rint(double) \
                      __asm__(\"own\");\nextern double nearbyint(double);\ndouble \
                      nearbyint(double v) { return v; }\ndouble f(double v) {\n#pragma STDC \
                      FENV_ROUND FE_UPWARD\n  return rint(v) + nearbyint(v);\n}\n";
        let text = stdout(&[LINUX, "-w", "--emit=ir"], source);
        let body = function(&text, "f");
        assert!(
            !bracketed_call(body, "own") && !bracketed_call(body, "nearbyint"),
            "{body}"
        );
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let jump = "#include <fenv.h>\n#include <setjmp.h>\n#include <stdio.h>\n#undef \
                    FE_UPWARD\n#pragma STDC FENV_ACCESS ON\njmp_buf jump;\ndouble own(double v) { \
                    longjmp(jump, 1); }\nextern double rint(double) __asm__(\"own\");\nstatic \
                    double f(double v) {\n#pragma STDC FENV_ROUND FE_UPWARD\n  return \
                    rint(v);\n}\nint main(void) {\n  fesetround(FE_DOWNWARD);\n  if (setjmp(jump) \
                    == 0) f(0.25);\n  printf(\"%d\\n\", fegetround());\n  return 0;\n}\n";
        assert_arms(&[], jump, every, "1024\n");
    }

    /// A call the mode brackets cannot end its function: `musttail` on one
    /// is refused by name, and bcc's optimizer marks no such call `tail`.
    #[test]
    fn a_bracketed_call_is_no_tail_call() {
        let refused = bcc(
            &[LINUX, "-w", "--emit=ir"],
            "double rint(double);\ndouble f(double v) {\n#pragma STDC FENV_ROUND FE_UPWARD\n  \
             __attribute__((musttail)) return rint(v);\n}\n",
        );
        assert!(!refused.status.success());
        assert!(
            String::from_utf8_lossy(&refused.stderr)
                .contains("a `musttail` call of a function computed in the constant rounding mode"),
            "{}",
            String::from_utf8_lossy(&refused.stderr)
        );
        let text = stdout(
            &[LINUX, "-w", "--opt=bcc", "--emit=ir"],
            "double rint(double);\ndouble f(double v) {\n#pragma STDC FENV_ROUND FE_UPWARD\n  \
             return rint(v);\n}\ndouble g(double v) { return rint(v); }\n",
        );
        assert!(
            function(&text, "f").contains("= call @rint") && !function(&text, "f").contains("tail"),
            "{text}"
        );
        assert!(function(&text, "g").contains("tail call @rint"), "{text}");
    }

    /// Every conversion a static initializer makes rounds in the constant
    /// mode, from `__float128`, `_Float16`, `__bf16` and integers of up to
    /// 128 bits as from the standard types: Clang 23.1.5's bits.
    #[test]
    fn static_conversions_round_in_the_constant_mode() {
        let source = "#pragma STDC FENV_ROUND FE_UPWARD\nstatic double d = \
                      0x1.00000000000008p+0Q;\nstatic long double ld = \
                      0x1.0000000000000001p+0Q;\nstatic _Float16 h = \
                      0x1.5555555555555555555555555555p-2Q;\nstatic float big = (((__int128) 1 << \
                      120) + 0x123456789);\nstatic __float128 q = (((__int128) 1 << 120) + \
                      0x123456789);\nstatic __bf16 b = 0x1.5555555555555p-2;\n#pragma STDC \
                      FENV_ROUND FE_DOWNWARD\nstatic float negative = (-((__int128) 1 << 120) - \
                      0x123456789);\nstatic _Float16 low = 0x1.5555555555555p-2;\nint keep(void) \
                      { return d + ld + h + big + q + b + negative + low > 0; }\n";
        let text = stdout(&[LINUX, "-w", "--emit=ir"], source);
        for (name, bytes) in [
            ("d", "010000000000f03f"),
            ("ld", "0100000000000080ff3f"),
            ("h", "5635"),
            ("big", "0100807b"),
            ("q", "68452301000000000000000000007740"),
            ("b", "ab3e"),
            ("negative", "010080fb"),
            ("low", "5535"),
        ] {
            let line = text
                .lines()
                .find(|line| line.starts_with(&format!("global @{name} ")))
                .unwrap_or_else(|| panic!("no {name}: {text}"));
            assert!(line.contains(&format!("bytes \"{bytes}")), "{name}: {line}");
        }
    }

    /// A `constexpr` object's initializer is evaluated during translation:
    /// in the constant mode, and in the default one under `FENV_ACCESS`.
    #[test]
    fn constexpr_initializers_fold_during_translation() {
        for (pragma, bytes) in [
            ("#pragma STDC FENV_ROUND FE_UPWARD", "565555555555d53f"),
            ("#pragma STDC FENV_ACCESS ON", "555555555555d53f"),
        ] {
            let source = format!(
                "double f(void) {{\n{pragma}\n  constexpr double d = 1.0 / 3.0;\n  static const \
                 double s = d;\n  return s;\n}}\n"
            );
            let text = stdout(&[LINUX, "-w", "--emit=ir"], &source);
            assert!(
                text.contains(&format!("bytes \"{bytes}\"")),
                "{pragma}: {text}"
            );
        }
    }

    /// `rintl`, `nearbyintl`, `lrintl` and `llrintl` round to an integer in
    /// the constant mode on every arm, the interpreter's x87 model too.
    #[test]
    fn long_double_rounding_to_integers_follows_the_mode() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let source = "int printf(const char *, ...);\nlong double rintl(long double);\nlong \
                      double nearbyintl(long double);\nlong lrintl(long double);\nlong long \
                      llrintl(long double);\nvolatile long double x = 0.25L;\nint main(void) \
                      {\n#pragma STDC FENV_ROUND FE_UPWARD\n  printf(\"%La %La %ld %lld\\n\", \
                      rintl(x), nearbyintl(-x), lrintl(x), llrintl(x));\n  return 0;\n}\n";
        assert_arms(&["-fno-math-errno"], source, every, "0x8p-3 -0x0p+0 1 1\n");
    }

    /// The x87 control word's and MXCSR's rounding fields are saved and
    /// restored apart on the native back end: a program can set them to two
    /// modes with inline assembly. LLVM's `llvm.get.rounding` and
    /// `llvm.set.rounding` keep one mode.
    #[test]
    fn the_native_back_end_restores_each_rounding_field() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let source =
            "#include <fenv.h>\n#include <stdio.h>\n#undef FE_UPWARD\nstatic unsigned short \
             cw(void) { unsigned short x; __asm__ volatile (\"fnstcw %0\" : \"=m\"(x)); return x; \
             }\nstatic unsigned mx(void) { unsigned x; __asm__ volatile (\"stmxcsr %0\" : \
             \"=m\"(x)); return x; }\nstatic void mxset(unsigned x) { __asm__ volatile (\"ldmxcsr \
             %0\" :: \"m\"(x)); }\nstatic double f(double a, double b) {\n#pragma STDC FENV_ROUND \
             FE_UPWARD\n  return a + b;\n}\nint main(void) {\n  fesetround(FE_DOWNWARD);\n  \
             mxset(mx() | 0x6000);\n  printf(\"%a %u %u\\n\", f(1, 0x1p-53), (cw() >> 10) & 3, \
             (mx() >> 13) & 3);\n  return 0;\n}\n";
        assert_arms(
            &[],
            source,
            |arm| arm.contains(&"native"),
            "0x1.0000000000001p+0 1 3\n",
        );
    }

    /// A constant `##` formed is read in the constant mode from the text of
    /// the tokens pasted, and a constant out of range in the mode is
    /// reported in it: upward, `1e-500` is the least subnormal and no
    /// warning, downward zero and one.
    #[test]
    fn pasted_and_tiny_constants_follow_the_mode() {
        let source = "#define CAT(a, b) a##b\n#pragma STDC FENV_ROUND FE_DOWNWARD\ndouble c = \
                      CAT(0., 1);\ndouble low = 1e-500;\n#pragma STDC FENV_ROUND \
                      FE_UPWARD\ndouble high = 1e-500;\nint keep(void) { return c + low + high > \
                      0; }\n";
        let output = bcc(&[LINUX, "--emit=ir", "-Wno-unknown-pragmas"], source);
        let text = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        for (name, value) in [
            ("c", "bytes \"999999999999b93f\""),
            ("low", "zero"),
            ("high", "bytes \"0100000000000000\""),
        ] {
            assert!(
                text.contains(&format!(
                    "global @{name} external size 8, align 8 = {value}"
                )),
                "{name}: {text}"
            );
        }
        assert_eq!(
            stderr.matches("floating constant is too small").count(),
            1,
            "{stderr}"
        );
        assert!(stderr.contains(":4:"), "{stderr}");
    }
}
