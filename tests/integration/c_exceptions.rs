//! Cleanups that run while an exception unwinds (`middle-end.md`, "Cleanups
//! while unwinding"): under `-fexceptions` a call that may unwind in the
//! scope of a `cleanup` variable gets a landing block, which the LLVM back
//! end emits as `invoke` and `landingpad` and the interpreter runs under
//! `_Unwind_ForcedUnwind`; the native and WebAssembly back ends refuse it by
//! name.
//!
//! The compile-only checks read no header and name their target, so they run
//! on every host; the programs run on an x86-64 Linux host.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "CLI tests own process arguments, output and temporary files."
)]
mod tests {
    use std::{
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

    const LINUX: &str = "--target=x86_64-unknown-linux-gnu";

    /// Calls in and out of two nested cleanup scopes: `g` may unwind,
    /// `quiet` is `nothrow`, `pure_` is `pure`.
    const SCOPES: &str = "
void g(void);
void h(int *);
int quiet(int) __attribute__((nothrow));
int pure_(int) __attribute__((pure));
int f(int a) {
    g();
    int x __attribute__((cleanup(h))) = a;
    g();
    {
        int y __attribute__((cleanup(h))) = a + 1;
        a += quiet(a) + pure_(a);
        g();
    }
    return a;
}
";

    fn bcc(args: &[&str], source: &str) -> Output {
        run_native(
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(["-w", "-nostdlibinc"])
                .args(args)
                .args(["--input", source])
                .env("NO_COLOR", "1")
                .env_remove("CPATH")
                .env_remove("C_INCLUDE_PATH"),
        )
        .unwrap()
    }

    /// The standard output of a compilation that must succeed.
    fn compiled(args: &[&str], source: &str) -> String {
        let output = bcc(args, source);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    /// The error a compilation that must fail reports.
    fn refused(args: &[&str], source: &str) -> String {
        let output = bcc(args, source);
        assert!(!output.status.success(), "{args:?} compiled");
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    #[test]
    fn calls_in_cleanup_scopes_get_landing_blocks() {
        let ir = compiled(&[LINUX, "-fexceptions", "--emit=ir"], SCOPES);
        // The first `g` is outside every scope, the other two in one each;
        // `quiet` is `nothrow` and `pure_` `pure`, which Clang's rules let
        // unwind no more than `nothrow`.
        assert!(
            ir.contains("block0(v0: i32):\n    call @g()\n    v1"),
            "{ir}"
        );
        assert_eq!(ir.matches("call @g()\n    try block").count(), 2, "{ir}");
        assert!(ir.contains("call @quiet(v0)\n    v6"), "{ir}");
        assert!(ir.contains("call @pure_(v0)\n    v7"), "{ir}");
        assert!(ir.contains("= landing_pad"), "{ir}");
        assert!(ir.contains("resume v"), "{ir}");
        // The inner cleanup's call on the normal exit may unwind into the
        // outer scope's cleanup; the outer one's into none.
        assert!(ir.contains("call @h(v9)\n    try block"), "{ir}");
        assert!(ir.contains("call @h(v10)\n    return"), "{ir}");
        // Under GCC's rules a `pure` callee may unwind.
        let gcc = compiled(
            &[
                LINUX,
                "-fexceptions",
                "--compiler-identity=gcc",
                "--emit=ir",
            ],
            SCOPES,
        );
        assert!(gcc.contains("call @pure_(v0)\n    try block"), "{gcc}");
        // Without the option nothing changes.
        let plain = compiled(&[LINUX, "--emit=ir"], SCOPES);
        assert!(!plain.contains("try block") && !plain.contains("landing_pad"));
    }

    #[test]
    fn a_cleanup_that_unwinds_while_unwinding_follows_the_identity() {
        // The inner cleanup's call on the unwinding path: GCC guards it with
        // the outer scope's landing block, Clang with one that aborts.
        let clang = compiled(&[LINUX, "-fexceptions", "--emit=ir"], SCOPES);
        assert!(clang.contains("call @abort()"), "{clang}");
        let gcc = compiled(
            &[
                LINUX,
                "-fexceptions",
                "--compiler-identity=gcc",
                "--emit=ir",
            ],
            SCOPES,
        );
        assert!(!gcc.contains("call @abort()"), "{gcc}");
    }

    #[test]
    fn the_llvm_back_end_emits_invokes_and_the_c_personality() {
        let llvm = compiled(&[LINUX, "-fexceptions", "--emit=llvm"], SCOPES);
        assert!(
            llvm.contains("personality ptr @__gcc_personality_v0"),
            "{llvm}"
        );
        assert!(llvm.contains("invoke void @g()"), "{llvm}");
        assert!(
            llvm.contains("landingpad { ptr, i32 }\n          cleanup"),
            "{llvm}"
        );
        assert!(llvm.contains("resume { ptr, i32 }"), "{llvm}");
        let mingw = compiled(
            &[
                "--target=x86_64-w64-windows-gnu",
                "-fexceptions",
                "--emit=llvm",
            ],
            SCOPES,
        );
        assert!(
            mingw.contains("personality ptr @__gcc_personality_seh0"),
            "{mingw}"
        );
    }

    #[test]
    fn back_ends_without_landing_pads_refuse_them_by_name() {
        let native = refused(
            &[LINUX, "-fexceptions", "--backend=native", "--emit=asm"],
            SCOPES,
        );
        assert!(
            native.contains(
                "the native back end does not emit landing pads yet; use the LLVM back end"
            ),
            "{native}"
        );
        let msvc = refused(
            &[
                "--target=x86_64-pc-windows-msvc",
                "-fexceptions",
                "--emit=llvm",
            ],
            SCOPES,
        );
        assert!(
            msvc.contains("runs cleanups while an exception unwinds"),
            "{msvc}"
        );
        // An untyped call is no call lowering can guard.
        let apply = "void h(int *); void g(void);
void *f(void *args) {
    int x __attribute__((cleanup(h))) = 0;
    return __builtin_apply(g, args, 16);
}";
        // `__builtin_apply` is GCC's.
        let gcc = "--compiler-identity=gcc";
        let untyped = refused(&[LINUX, gcc, "-fexceptions", "--emit=ir"], apply);
        assert!(
            untyped.contains("`__builtin_apply` in the scope of a cleanup under -fexceptions"),
            "{untyped}"
        );
        drop(compiled(&[LINUX, gcc, "--emit=ir"], apply));
        // A unit without a cleanup scope compiles on the native back end.
        let none = "void g(void); int f(void) { g(); return 1; }";
        drop(compiled(
            &[LINUX, "-fexceptions", "--backend=native", "--emit=asm"],
            none,
        ));
    }

    #[test]
    fn exceptions_define_their_macro_where_the_compilers_do() {
        let probe = "#ifdef __EXCEPTIONS\nyes\n#else\nno\n#endif\n";
        for (args, expected) in [
            (&[LINUX, "-fexceptions"][..], "yes"),
            (&[LINUX], "no"),
            (&[LINUX, "-fexceptions", "--compiler-identity=gcc"], "yes"),
            (&["--target=x86_64-w64-windows-gnu", "-fexceptions"], "yes"),
            (&["--target=x86_64-pc-windows-msvc", "-fexceptions"], "no"),
        ] {
            let text = compiled(&[args, &["-E", "-P"]].concat(), probe);
            assert_eq!(text.trim(), expected, "{args:?}");
        }
    }

    /// `main` calls `f(2)`, which calls itself down to `f(0)`, which unwinds
    /// by force: each frame runs its cleanups innermost first, and the stop
    /// function ends the unwind at `main`'s own cleanup by `longjmp`.
    const FORCED: &str = r#"
#include <unwind.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static jmp_buf env;
static int done;
static _Unwind_Reason_Code stop(int version, _Unwind_Action actions,
                                _Unwind_Exception_Class c, struct _Unwind_Exception *e,
                                struct _Unwind_Context *context, void *argument) {
    if (actions & _UA_END_OF_STACK)
        abort();
    if (done)
        longjmp(env, 1);
    return _URC_NO_REASON;
}
static void h(int *p) { printf("cleanup %d\n", *p); }
static void last(int *p) { printf("last %d\n", *p); done = 1; }
static void unwind(void) {
    struct _Unwind_Exception *e = malloc(sizeof *e);
    memset(e, 0, sizeof *e);
    _Unwind_ForcedUnwind(e, stop, 0);
    abort();
}
static int f(int n) {
    int a __attribute__((cleanup(h))) = n;
    {
        int b __attribute__((cleanup(h))) = n + 10;
        char vla[n + 1];
        vla[0] = 0;
        if (n == 0)
            unwind();
        else
            f(n - 1 + vla[0]);
    }
    int c __attribute__((cleanup(h))) = n + 20;
    return n;
}
static void barrier(void) {
    int z __attribute__((cleanup(last))) = 42;
    f(2);
}
int main(void) {
    if (setjmp(env) == 0)
        barrier();
    else
        printf("jumped\n");
    return 0;
}
"#;

    const FORCED_OUTPUT: &str =
        "cleanup 10\ncleanup 0\ncleanup 11\ncleanup 1\ncleanup 12\ncleanup 2\nlast 42\njumped\n";

    /// The programs run on an x86-64 Linux host.
    fn host() -> bool {
        let runs = cfg!(all(target_arch = "x86_64", target_os = "linux"));
        if !runs {
            eprintln!("skipping: the programs run on an x86-64 Linux host");
        }
        runs
    }

    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-c-exceptions-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    /// What `source` prints when built with `args` and run, which must exit
    /// with status 0.
    fn run(args: &[&str], source: &str) -> String {
        let executable = temporary("program.exe");
        let built = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["-w", LINUX])
            .args(args)
            .args(["--input", source, "-o", executable.to_str().unwrap()])
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        let output = run_native(&mut Command::new(&executable)).unwrap();
        std::fs::remove_file(&executable).unwrap();
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    #[test]
    fn forced_unwinding_runs_the_cleanups_on_every_arm() {
        if !host() {
            return;
        }
        assert_every_arm(FORCED, FORCED_OUTPUT, FORCED_OUTPUT);
    }

    /// What `source` prints under `-fexceptions` on the LLVM arms, with and
    /// without bcc's optimizer, and in the interpreter: `expected`, and
    /// `gcc` under the GCC identity.
    fn assert_every_arm(source: &str, expected: &str, gcc: &str) {
        for arm in [
            &["--llvm-opt=O0"][..],
            &["--opt=bcc"],
            &["--llvm-opt=O2"],
            &["--opt=bcc", "--llvm-opt=O2", "--compiler-identity=gcc"],
            &["--llvm-opt=O0", "-fstack-protector-all"],
        ] {
            let printed = run(&[arm, &["-fexceptions"]].concat(), source);
            let expected = if arm.contains(&"--compiler-identity=gcc") {
                gcc
            } else {
                expected
            };
            assert_eq!(printed, expected, "{arm:?}");
        }
        for arm in [&["--interpret"][..], &["--interpret", "--opt=bcc"]] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(["-w", LINUX, "-fexceptions"])
                .args(arm)
                .args(["--input", source])
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                expected,
                "{arm:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    /// A library call computed in a constant rounding mode (`#pragma STDC
    /// FENV_ROUND`) in a cleanup's scope: `rint` is a builtin that does not
    /// unwind, so it gets no landing block and its bracket closes after it
    /// (lowering made the bracket's restore follow the guarded call, which
    /// the verifier refused), while the call that unwinds by force still
    /// runs the cleanups. Upward, `rint (2.5)` is 3 and `3 + 1.0 / 3` is
    /// `0x1.aaaaaaaaaaaabp+1`; the GCC identity ignores the pragma, so
    /// there `rint (2.5)` rounds to even and the sum is not printed.
    const ROUNDED: &str = r#"
#include <unwind.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
double rint(double);
static jmp_buf env;
static int done;
static volatile double x = 2.5, three = 3.0;
static _Unwind_Reason_Code stop(int version, _Unwind_Action actions,
                                _Unwind_Exception_Class c, struct _Unwind_Exception *e,
                                struct _Unwind_Context *context, void *argument) {
    if (actions & _UA_END_OF_STACK)
        abort();
    if (done)
        longjmp(env, 1);
    return _URC_NO_REASON;
}
static void h(int *p) { printf("cleanup %d\n", *p); }
static void last(int *p) { printf("last %d\n", *p); done = 1; }
static void unwind(void) {
    struct _Unwind_Exception *e = malloc(sizeof *e);
    memset(e, 0, sizeof *e);
    _Unwind_ForcedUnwind(e, stop, 0);
    abort();
}
static double f(int n) {
#pragma STDC FENV_ROUND FE_UPWARD
    int a __attribute__((cleanup(h))) = n;
    double r = rint(x);
    printf("rint %g\n", r);
#ifdef __clang__
    printf("sum %a\n", r + 1.0 / three);
#endif
    if (n == 0)
        unwind();
    return r + f(n - 1);
}
static void barrier(void) {
    int z __attribute__((cleanup(last))) = 42;
    f(1);
}
int main(void) {
    if (setjmp(env) == 0)
        barrier();
    else
        printf("jumped\n");
    return 0;
}
"#;

    #[test]
    fn a_rounded_library_call_in_a_cleanup_scope_unwinds_on_every_arm() {
        if !host() {
            return;
        }
        let cleanups = "cleanup 0\ncleanup 1\nlast 42\njumped\n";
        let sum = "sum 0x1.aaaaaaaaaaaabp+1\n";
        assert_every_arm(
            ROUNDED,
            &format!("rint 3\n{sum}rint 3\n{sum}{cleanups}"),
            &format!("rint 2\nrint 2\n{cleanups}"),
        );
    }

    /// glibc's `pthread_cleanup_push` is a `cleanup` variable when the
    /// compiler defines `__EXCEPTIONS`, and `pthread_exit` and
    /// `pthread_cancel` unwind the thread by force.
    const THREADS: &str = r#"
#include <pthread.h>
#include <stdio.h>
#include <unistd.h>
static void handler(void *arg) { printf("cleanup %s\n", (const char *) arg); fflush(stdout); }
static void *exiting(void *arg) {
    pthread_cleanup_push(handler, "outer");
    pthread_cleanup_push(handler, "inner");
    pthread_exit((void *) 7);
    pthread_cleanup_pop(0);
    pthread_cleanup_pop(0);
    return arg;
}
static void *cancelled(void *arg) {
    pthread_cleanup_push(handler, "cancelled");
    for (;;) {
        pthread_testcancel();
        usleep(1000);
    }
    pthread_cleanup_pop(0);
    return arg;
}
int main(void) {
    pthread_t t;
    void *result;
    pthread_create(&t, 0, exiting, 0);
    pthread_join(t, &result);
    printf("exit %ld\n", (long) result);
    pthread_create(&t, 0, cancelled, 0);
    pthread_cancel(t);
    pthread_join(t, &result);
    printf("cancel %d\n", result == PTHREAD_CANCELED);
    return 0;
}
"#;

    #[test]
    fn thread_cleanup_handlers_run_on_exit_and_cancellation() {
        if !host() {
            return;
        }
        let ir = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["-w", LINUX, "-fexceptions", "--emit=ir", "--input", THREADS])
            .output()
            .unwrap();
        // The handlers are `cleanup` variables, not glibc's `setjmp` buffers.
        let ir = String::from_utf8(ir.stdout).unwrap();
        assert!(ir.contains("landing_pad"), "{ir}");
        for arm in [&["--llvm-opt=O0"][..], &["--opt=bcc", "--llvm-opt=O2"]] {
            let printed = run(&[arm, &["-fexceptions", "-lpthread"]].concat(), THREADS);
            assert_eq!(
                printed, "cleanup inner\ncleanup outer\nexit 7\ncleanup cancelled\ncancel 1\n",
                "{arm:?}"
            );
        }
    }
}
