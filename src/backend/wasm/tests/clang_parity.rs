//! Programs that Clang's WebAssembly target compiles and runs (or refuses
//! by name), from the failures of GCC's c-torture execute tests on the
//! WebAssembly arm (`docs/research/wasm-arm-triage-2026-12-19.md`).

use super::execution::{
    compile,
    node_available,
    run,
    validate,
};
use crate::target::Target;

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

/// bcc assembles no WebAssembly text, and a constraint naming an x86
/// register has no meaning here (Clang rejects it): both are refused by
/// name rather than run without their effect.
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
            "inline assembly operands constrained to x86 registers",
        ),
    ] {
        let error = compile(source, Target::Wasm32Wasi, false).unwrap_err();
        assert!(error.contains(construct), "{error}");
    }
}
