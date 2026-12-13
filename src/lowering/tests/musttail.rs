//! `musttail` calls: the marker on the call that ends the function, the
//! result object handed on, the storage of variable length arrays left to
//! the frame's release, and the refusal of a `cleanup` the call would skip.

use super::*;

#[test]
fn a_musttail_call_ends_its_function() {
    let text = functions(&lowered(
        "int g(int); int f(int x) { [[clang::musttail]] return (g(x + 1)); }\n_Bool b(int); _Bool \
         c(int x) { __attribute__((musttail)) return b(x); }",
    ));
    assert!(
        text.contains("    v3 = musttail call @g(v2)\n    return v3\n"),
        "{text}"
    );
    assert!(
        text.contains("    v1 = musttail call @b(v0)\n    return v1\n"),
        "{text}"
    );
}

#[test]
fn a_musttail_call_fills_the_callers_result_object() {
    for result in [
        "struct S { long a, b, c; }",
        "struct R { long a, b; }",
        "_Complex double",
    ] {
        let text = functions(&lowered(&format!(
            "typedef {result} T; T g(int); T f(int x) {{ [[clang::musttail]] return g(x); }}"
        )));
        assert!(
            text.contains("block0(v0: ptr, v1: i32):\n    musttail call @g(v0, v1)\n    return\n"),
            "{result}: {text}"
        );
    }
}

#[test]
fn a_musttail_return_releases_no_array_storage() {
    let text = functions(&lowered(
        "int g(int); int f(int n) { int a[n]; a[0] = n; [[clang::musttail]] return g(a[0]); }",
    ));
    assert!(!text.contains("stack_restore"), "{text}");
    assert!(text.contains("musttail call @g("), "{text}");
}

#[test]
fn a_musttail_return_out_of_a_cleanup_scope_is_refused() {
    assert_eq!(
        lower(
            "void done(int *); int g(int);\nint f(int x) { int __attribute__((cleanup(done))) l = \
             x; [[clang::musttail]] return g(l); }"
        ),
        Err(vec![
            "cannot perform a tail call from this return statement".to_owned()
        ])
    );
}

#[test]
fn the_gcc_identity_does_not_know_musttail() {
    // GCC 14 has no `musttail`: the call is an ordinary one.
    let text = functions(
        &lower_with(
            "int g(int); int f(int x) { [[gnu::musttail]] return g(x); }",
            crate::configuration::CompilerConfiguration::default()
                .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc),
        )
        .unwrap(),
    );
    assert!(text.contains("= call @g(v0)"), "{text}");
}
