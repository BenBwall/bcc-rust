//! Programs that Clang's WebAssembly target compiles and runs (or refuses
//! by name), from the failures of GCC's c-torture execute tests on the
//! WebAssembly arm (`docs/research/wasm-arm-triage-2026-12-19.md`).

use super::execution::{
    compile,
    compile_configured,
    compile_with,
    node_available,
    run,
    validate,
};
use crate::{
    configuration::{
        CStandard,
        CompilerConfiguration,
        ExtensionPolicy,
    },
    target::{
        CodeOptions,
        Target,
    },
};

/// Compiles `source` for WASI, unoptimized and optimized, and checks that
/// each module validates and exits with `status`.
fn runs_with_status(name: &str, source: &str, status: i32) {
    for optimize in [false, true] {
        let label = format!("{name}{}", if optimize { "-O" } else { "" });
        let bytes = compile(source, Target::Wasm32Wasi, optimize)
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        validate(&label, &bytes).unwrap_or_else(|error| panic!("{label}: {error}"));
        let run = run(&label, &bytes);
        assert_eq!(run.status, status, "{label}: {}", run.stderr);
    }
}

/// An empty template is an optimization barrier: a tied output takes its
/// input's value, an untied register output reads as zero, as a local
/// nothing wrote does, and memory operands and clobbers need no code
/// (`pr49218.c`, `memcpy-a1.c` and 70 more).
#[test]
fn empty_inline_assembly_runs_as_a_barrier() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly inline assembly test");
        return;
    }
    let source = "int main(void) {\n  int x = 5, y = 7; long long w = 1LL << 40; double d = \
                  2.5;\n  char c = -3; void *p = &x;\n  __asm__ volatile (\"\" : \"+r\" (x));\n  \
                  __asm__ (\"\" : \"=r\" (y) : \"0\" (x + 1));\n  __asm__ (\" \\n\\t\" : \"+r\" \
                  (w), \"+g\" (d), \"+r\" (c) : \"m\" (x), \"i\" (4) : \"memory\");\n  __asm__ \
                  (\"\" : \"+r\" (p));\n  int kept = 9; __asm__ (\"\" : \"=r\" (kept));\n  return \
                  x == 5 && y == 6 && w == 1LL << 40 && d == 2.5 && c == -3\n    && p == &x && \
                  kept == 0 ? 0 : 1;\n}\n";
    runs_with_status("asm-barrier", source, 0);
}

/// bcc assembles no WebAssembly text, so a template with instructions is
/// refused by name rather than run without its effect; a constraint
/// naming an x86 register is an error of semantic analysis, as of Clang's
/// (`semantic_analysis/tests/assembly.rs`).
#[test]
fn inline_assembly_with_instructions_is_refused_by_name() {
    for (source, construct) in [
        (
            "int main(void) { int x = 1; __asm__ (\"i32.const 0\\ndrop\" : \"+r\" (x)); return x; \
             }",
            "inline assembly with instructions in its template",
        ),
        (
            "int main(void) { int x = 1; __asm__ (\"\" : \"+a\" (x)); return x - 1; }",
            "the program has errors",
        ),
    ] {
        let error = compile(source, Target::Wasm32Wasi, false).unwrap_err();
        assert!(error.contains(construct), "{error}");
    }
}

/// A call whose type differs from the callee's reaches it directly, as
/// LLVM's `WebAssemblyFixFunctionBitcasts` wrapper calls it, instead of
/// trapping in `call_indirect` (`20051012-1.c`, `920501-1.c`, `921202-1.c`):
/// extra arguments are dropped, `long double` and `__int128` ones too, an
/// `int` passes for a pointer, which is its 32 bits (`20001101.c`),
/// missing ones and a missing result are zero, and a variadic definition
/// takes the extra arguments as its variadic ones, as with Clang 23. Any
/// other difference, an integer for a `float` of its width or a result of
/// another type included, traps before the callee runs, as Clang's code
/// traps (`docs/research/wasm-arm-triage-2026-12-19.md`, "Call adapter").
#[test]
fn calls_of_another_type_reach_the_function() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly call adapter test");
        return;
    }
    let source = "#include <stdarg.h>\nint isnull();\nunsigned two() { return 2; }\nint add(int \
                  a, int b) { return a + b; }\nvoid nothing() {}\nlong double ld(long double x) { \
                  return x; }\n__int128 wide(__int128 x) { return x; }\nint sum(int n, ...) { \
                  va_list ap; va_start(ap, n); int s = 0; while (n--) s += va_arg(ap, int); \
                  va_end(ap); return s; }\nint main(void) {\n  if (two(1, 2.0) != 2) return 1;\n  \
                  if (((int (*)(int))add)(40) != 40) return 2;\n  if (((int (*)(void))nothing)() \
                  != 0) return 3;\n  ((void (*)(int))two)(5);\n  if (((long double (*)(long \
                  double, int))ld)(4.5L, 1) != 4.5L) return 4;\n  if (((__int128 (*)(__int128, \
                  int))wide)(7, 1) != 7) return 5;\n  if (((int (*)(int, int, int))sum)(2, 40, 2) \
                  != 42) return 6;\n  if (!isnull(0)) return 7;\n  return 0;\n}\nint isnull(p) \
                  char *p; { return p == 0; }\n";
    runs_with_status("adapted", source, 0);
    for (name, source) in [
        (
            "adapted-reinterpret",
            "#include <stdio.h>\nint f(float a) { puts(\"called\"); return a == 1.0f; }\nint \
             main(void) { return ((int (*)(int))f)(0x3f800000); }\n",
        ),
        (
            "adapted-width",
            "#include <stdio.h>\nlong long f(long long v) { puts(\"called\"); return v; }\nint \
             main(void) { return ((int (*)(int))f)(7); }\n",
        ),
        (
            "adapted-narrow",
            "#include <stdio.h>\nint f(signed char a) { puts(\"called\"); return a; }\nint \
             main(void) { return ((int (*)(int))f)(255); }\n",
        ),
        (
            "adapted-result",
            "#include <stdio.h>\nlong long f(void) { puts(\"called\"); return 42; }\nint \
             main(void) { return ((int (*)(void))f)(); }\n",
        ),
    ] {
        let bytes = compile(source, Target::Wasm32Wasi, false).unwrap();
        validate(name, &bytes).unwrap();
        let run = run(name, &bytes);
        assert_eq!(run.status, 132, "{name}: {run:?}");
        assert!(run.stdout.is_empty(), "{name}: {run:?}");
    }
}

/// A program's `malloc` of another type than the bundled C library's
/// replaces it, as wasm-ld lets it, and the library's calls of the other
/// type trap rather than making the module invalid
/// (`review/lib-signature.c`); the program's own calls reach it.
#[test]
fn replacements_of_another_type_keep_the_module_valid() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly replacement test");
        return;
    }
    let source = "#include <string.h>\nvoid *malloc(void) { return 0; }\nint main(int argc, char \
                  **argv) { if (argc > 5) return strdup(\"hi\") != 0; return malloc() == 0 ? 0 : \
                  1; }\n";
    for optimize in [false, true] {
        let mismatches = compile_with(source, Target::Wasm32Wasi, optimize, |compiled| {
            compiled
                .mismatches
                .iter()
                .map(|&name| name.to_owned())
                .collect::<Vec<_>>()
        })
        .unwrap();
        assert_eq!(mismatches, ["malloc"]);
    }
    runs_with_status("replacement", source, 0);
}

/// A program's definition of a name the bundled C library defines replaces
/// the library's, as one in an object file replaces an archive member, and
/// the library's own calls reach it (`20090711-1.c` defines `div`).
#[test]
fn program_definitions_replace_the_runtime_s() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly runtime override test");
        return;
    }
    let source = "#include <stdlib.h>\nint calls;\nint abs(int x) { calls++; return x < 0 ? -x : \
                  x; }\nint main(void) { return abs(-4) == 4 && calls == 1 ? 0 : 1; }\n";
    runs_with_status("override", source, 0);
}

/// The bundled headers spell `restrict` as `__restrict`, which C89 and
/// GNU89 modes, where `restrict` is an ordinary identifier, also accept
/// (`920501-9.c`, `930513-1.c`).
#[test]
fn bundled_headers_compile_in_c89_modes() {
    let source = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include \
                  <inttypes.h>\nint main(void) { char b[8]; return sprintf(b, \"%d\", 4) != 1; }\n";
    for gnu in [false, true] {
        let configuration = CompilerConfiguration::new(CStandard::C89, ExtensionPolicy::Allow)
            .with_target(Target::Wasm32Wasi)
            .with_gnu_extensions(gnu);
        compile_configured(source, configuration, false, |_| ())
            .unwrap_or_else(|error| panic!("C89, GNU {gnu}: {error}"));
    }
}

/// `setjmp` cannot work without the exception-handling proposal: the
/// bundled `<setjmp.h>` is an error, as wasi-libc's is for Clang, and a
/// program that declares `setjmp` itself is refused by name rather than
/// for an undefined symbol (`pr56982.c`, `20210505-1.c`).
#[test]
fn setjmp_is_refused_by_name() {
    let header = "#include <setjmp.h>\njmp_buf b;\nint main(void) { return setjmp(b); }\n";
    assert_eq!(
        compile(header, Target::Wasm32Wasi, false).unwrap_err(),
        "the program has errors"
    );
    let declared = "typedef long long jmp_buf[8];\nint setjmp(jmp_buf);\nvoid longjmp(jmp_buf, \
                    int);\njmp_buf b;\nint main(void) { if (setjmp(b)) return 0; longjmp(b, 1); \
                    }\n";
    let error = compile(declared, Target::Wasm32Wasi, false).unwrap_err();
    assert!(
        error.contains("setjmp and other functions that return twice"),
        "{error}"
    );
}

/// The dynamic object size of a `strdup` copy calls `strlen`, whose result
/// is the 32-bit `size_t` here: declared as `i64`, it made the module
/// invalid (`tests/fixtures/programs/gcc_dg_object_size_dynamic.c`).
#[test]
fn dynamic_sizes_of_string_copies_validate() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly object size test");
        return;
    }
    let source = "#include <string.h>\nstatic char text[] = \"hello\";\nsize_t copied(const char \
                  *s) {\n  char *c = strdup(s);\n  return __builtin_dynamic_object_size(c, \
                  0);\n}\nint main(void) { return (int)copied(text); }\n";
    runs_with_status("strdup-size", source, 6);
}

/// `<fenv.h>` as wasi-libc has it for floating point that rounds to nearest
/// and keeps no status flags: `FE_TONEAREST` is the only direction, no
/// exception macro is defined, and no flag is ever set (9 gcc.dg tests
/// Clang's WebAssembly target runs, such as
/// `torture/fp-uint64-convert-double-1.c`).
#[test]
fn fenv_rounds_to_nearest_and_raises_nothing() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly <fenv.h> test");
        return;
    }
    let source = "#include <fenv.h>\nint main(void) {\n  fenv_t env;\n  fexcept_t flags;\n#if \
                  defined FE_UPWARD || defined FE_INEXACT || FE_ALL_EXCEPT != 0\n  return \
                  9;\n#endif\n  if (fegetround() != FE_TONEAREST || fesetround(FE_TONEAREST) != \
                  0) return 1;\n  if (fesetround(1) == 0) return 2;\n  \
                  feraiseexcept(FE_ALL_EXCEPT);\n  if (fetestexcept(FE_ALL_EXCEPT)) return 3;\n  \
                  if (fegetexceptflag(&flags, FE_ALL_EXCEPT) || flags) return 4;\n  if \
                  (feholdexcept(&env) || feupdateenv(&env) || fesetenv(FE_DFL_ENV)) return 5;\n  \
                  return 0;\n}\n";
    runs_with_status("fenv", source, 0);
}

/// POSIX's `posix_memalign`, which the bundled C library lacked
/// (`gcc.dg/torture/pr60092.c`): the alignment of a pointer at least, the
/// error returned.
#[test]
fn posix_memalign_aligns_and_returns_its_error() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly posix_memalign test");
        return;
    }
    let source = "#include <stdlib.h>\n#include <errno.h>\nint main(void) {\n  void *p = 0;\n  if \
                  (posix_memalign(&p, 2, 8) != EINVAL || p) return 1;\n  if (posix_memalign(&p, \
                  64, 100) || (unsigned long)p % 64) return 2;\n  free(p);\n  errno = 123;\n  \
                  return posix_memalign(&p, 16, (size_t)-1) == ENOMEM && errno == 123 ? 0 : \
                  3;\n}\n";
    runs_with_status("posix-memalign", source, 0);
}

/// The configuration `-mtail-call` selects, or Clang's default without it.
fn tail_calls(enabled: bool) -> CompilerConfiguration {
    CompilerConfiguration::default()
        .with_target(Target::Wasm32Wasi)
        .with_gnu_extensions(true)
        .with_code_options(CodeOptions {
            wasm_tail_call: enabled,
            ..CodeOptions::default()
        })
}

/// With `-mtail-call` a `musttail` call, direct or through a pointer, is a
/// `return_call`, so ten million mutually recursive calls run in constant
/// stack, as Clang's do, unoptimized and optimized: the inliner keeps a
/// `musttail` callee that makes `musttail` calls a call. Without the
/// option Clang does not know the attribute, whose call is an ordinary
/// one, and neither does bcc.
#[test]
fn musttail_calls_return_call_under_mtail_call() {
    let source = "int odd(unsigned n);\nint (*volatile next)(unsigned) = odd;\nint even(unsigned \
                  n) {\n  if (n == 0) return 1;\n  __attribute__((musttail)) return next(n - \
                  1);\n}\nint odd(unsigned n) {\n  if (n == 0) return 0;\n  \
                  __attribute__((musttail)) return even(n - 1);\n}\nint main(void) { return \
                  even(10000000) ? 0 : 1; }\n";
    let text = |enabled, optimize| {
        compile_configured(source, tail_calls(enabled), optimize, |compiled| {
            let mut text = String::new();
            compiled.write_text(&mut text).unwrap();
            (compiled.bytes.to_vec(), text)
        })
        .unwrap()
    };
    assert!(!text(false, false).1.contains("return_call"));
    for optimize in [false, true] {
        let (bytes, text) = text(true, optimize);
        assert!(
            text.contains("return_call $even") && text.contains("return_call_indirect"),
            "optimize {optimize}:\n{text}"
        );
        if !node_available() {
            eprintln!("note: node is not on the path; skipping the WebAssembly tail-call run");
            continue;
        }
        validate("tail-calls", &bytes).unwrap();
        let run = run("tail-calls", &bytes);
        assert_eq!(run.status, 0, "optimize {optimize}: {}", run.stderr);
    }
}

/// `-mtail-call` defines `__wasm_tail_call__` and makes `musttail` an
/// attribute `__has_attribute` knows, as in Clang 23.
#[test]
fn tail_call_feature_answers_as_clang() {
    for enabled in [false, true] {
        let want = u8::from(enabled);
        let source = format!(
            "#if __has_attribute(musttail) != {want} || defined(__wasm_tail_call__) != \
             {want}\n#error mismatch\n#endif\nint main(void) {{ return 0; }}\n"
        );
        compile_configured(&source, tail_calls(enabled), false, |_| ())
            .unwrap_or_else(|error| panic!("-mtail-call {enabled}: {error}"));
    }
}

/// A tail call that passes a structure through the caller's frame cannot
/// leave that frame first, so it is refused by name (by ABI lowering, as
/// on every target whose convention passes it in memory), as LLVM refuses
/// a WebAssembly tail call with stack arguments.
#[test]
fn tail_calls_with_arguments_in_memory_are_refused() {
    let source = "struct pair { int a, b; };\nint take(struct pair p) { return p.a + p.b; }\nint \
                  give(struct pair p) { __attribute__((musttail)) return take(p); }\nint \
                  main(void) { struct pair p = { 1, 2 }; return give(p) - 3; }\n";
    let error = compile_configured(source, tail_calls(true), false, |_| ()).unwrap_err();
    assert!(error.contains("MustTailArgument"), "{error}");
}

/// The bundled C library's own calls of its external functions reach a
/// program's replacement, as wasi-libc's, whose functions are archive
/// members of their own, do: `strdup` calls the program's `strlen`, which
/// the library's optimizer used to inline into it (`review/lib-strlen.c`).
#[test]
fn library_calls_reach_the_program_s_replacements() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly interposition test");
        return;
    }
    let source = "#include <string.h>\nint hits;\nsize_t strlen(const char *s) { hits++; size_t n \
                  = 0; while (s[n]) n++; return n; }\nint main(void) { char *p = strdup(\"abc\"); \
                  return hits == 1 && p[2] == 'c' ? 0 : 1; }\n";
    runs_with_status("interposed-strlen", source, 0);
}

/// Under `-mtail-call` a `musttail` call whose `long double` result goes
/// through memory passes on the address the caller's caller gave, as
/// Clang does, so the chain still runs in bounded stack
/// (`review/tail-wide-result.c`).
#[test]
fn musttail_calls_forward_a_result_in_memory() {
    let source = "long double g(long double x, unsigned n);\nlong double f(long double x, \
                  unsigned n) { if (n == 0) return x + 1; __attribute__((musttail)) return g(x, n \
                  - 1); }\nlong double g(long double x, unsigned n) { __attribute__((musttail)) \
                  return f(x, n); }\nint main(void) { return f(41.0L, 1000000) != 42.0L; }\n";
    let (bytes, text) = compile_configured(source, tail_calls(true), false, |compiled| {
        let mut text = String::new();
        compiled.write_text(&mut text).unwrap();
        (compiled.bytes.to_vec(), text)
    })
    .unwrap();
    assert!(
        text.contains("return_call $g") && text.contains("return_call $f"),
        "{text}"
    );
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly tail-call run");
        return;
    }
    validate("tail-wide", &bytes).unwrap();
    let run = run("tail-wide", &bytes);
    assert_eq!(run.status, 0, "{}", run.stderr);
}

/// The freestanding target refuses `setjmp` by name too, also when only its
/// address is taken, rather than importing it (`review/sj-pointer.c`).
#[test]
fn freestanding_setjmp_is_refused_by_name() {
    for source in [
        "int setjmp(void *);\nint (*volatile p)(void *) = setjmp;\nint run(void) { char b[256]; \
         return p(b); }\n",
        "int setjmp(void *);\nint run(void) { char b[256]; return setjmp(b); }\n",
    ] {
        let error = compile(source, Target::Wasm32Unknown, false).unwrap_err();
        assert!(
            error.contains("setjmp and other functions that return twice"),
            "{error}"
        );
    }
}

/// An implicitly declared C library function is called through an open
/// parameter list (`int putchar()`, as Clang emits the call) and reaches
/// the bundled library's prototyped definition through the adapter.
#[test]
fn implicit_library_declarations_reach_the_runtime() {
    if !node_available() {
        eprintln!("note: node is not on the path; skipping the WebAssembly implicit call test");
        return;
    }
    let source = "int main() { putchar(72); puts(\"i\"); return putchar(10) == 10 ? 0 : 1; }\n";
    let configuration = CompilerConfiguration::new(CStandard::C89, ExtensionPolicy::Allow)
        .with_target(Target::Wasm32Wasi)
        .with_gnu_extensions(true);
    for optimize in [false, true] {
        let bytes = compile_configured(source, configuration, optimize, |compiled| {
            compiled.bytes.to_vec()
        })
        .unwrap();
        validate("implicit", &bytes).unwrap();
        let run = run("implicit", &bytes);
        assert_eq!(
            (run.status, run.stdout.as_str()),
            (0, "Hi\n\n"),
            "{}",
            run.stderr
        );
    }
}
