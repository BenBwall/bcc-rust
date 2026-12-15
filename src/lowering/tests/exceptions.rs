//! Calls in cleanup scopes under `-fexceptions`: which of them end their
//! block with `try`.

use super::*;

#[test]
fn a_call_in_a_constant_rounding_bracket_is_not_guarded() {
    // `rint` is the C library's, which GCC and Clang know as a builtin that
    // does not unwind; its bracket's restore follows it in its block. The
    // program's own `g` may unwind into the cleanup.
    let text = functions(
        &lower_with(
            "double rint(double); double g(double); void done(int *);\ndouble f(double x) \
             {\n#pragma STDC FENV_ROUND FE_UPWARD\nint c __attribute__((cleanup(done))) = \
             1;\nreturn rint(x) + g(x);\n}",
            crate::configuration::CompilerConfiguration::default().with_exceptions(true),
        )
        .unwrap(),
    );
    assert!(
        text.contains("= call @rint(v0)\n    restore_rounding v"),
        "{text}"
    );
    assert!(text.contains("= call @g(v0)\n    try block"), "{text}");
}
