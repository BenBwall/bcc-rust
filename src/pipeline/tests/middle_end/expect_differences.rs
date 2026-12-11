//! Where bcc evaluates the expected value of a `__builtin_expect` that GCC
//! or Clang drops. bcc decides whether the value operand is a constant by
//! its own constant-expression rules, so a hint with side effects runs in
//! a few forms the claimed compiler folds; evaluating it is the
//! conservative side. Each case pins bcc's present answer (the exit status
//! counts the hint's evaluations), so that a change to it is deliberate;
//! `language-standards.md` lists them.
//! GNU extension: GCC manual, "Other Builtins", `__builtin_expect`.

use super::*;

fn evaluations(source: &str, identity: CompilerIdentity, optimize: bool) -> i32 {
    with_configured_module(
        source,
        Target::LinuxGnu,
        optimize,
        Profile::PreAbi,
        CompilerConfiguration::default()
            .with_target(Target::LinuxGnu)
            .with_compiler_identity(identity),
        |module, target| interpret(module, target).0,
    )
}

#[test]
fn expect_hints_bcc_evaluates_where_the_compiler_drops_them() {
    // GCC and Clang drop the hint at -O0 and -O2: a late query in a
    // discarded arm makes bcc's optimized call one answered late.
    let dead_late = "int main(int argc, char **argv) { int seen = 0; (void)argv; \
                     (void)__builtin_expect(1 ? 8 : __builtin_constant_p(argc), ++seen); return \
                     seen; }";
    for identity in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        assert_eq!(evaluations(dead_late, identity, false), 0, "{identity:?}");
        assert_eq!(evaluations(dead_late, identity, true), 1, "{identity:?}");
    }
    // Clang drops the outer hint when the inner call folds with a query
    // it leaves unanswered in its own hint; GCC's identity drops it too.
    let inner_late = "int main(int argc, char **argv) { int seen = 0; (void)argv; \
                      (void)__builtin_expect(__builtin_expect(8, __builtin_constant_p(argc)), \
                      ++seen); return seen; }";
    assert_eq!(evaluations(inner_late, CompilerIdentity::Gcc, false), 0);
    assert_eq!(evaluations(inner_late, CompilerIdentity::Clang, false), 1);
    // Both fold `*"a"`, which bcc takes for no constant.
    let indirection =
        "int main(void) { int seen = 0; (void)__builtin_expect(*\"a\", ++seen); return seen; }";
    for identity in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        assert_eq!(evaluations(indirection, identity, false), 1, "{identity:?}");
    }
}
