//! `signal`, `raise` and `abort` in the interpreter, on each target's C
//! library: glibc and musl keep a handler installed and block its signal
//! while it runs; the Universal CRT has six signals, resets a handler to
//! `SIG_DFL` before calling it, and ends the program with status 3 by
//! default. `tests/fixtures/programs/signal_handlers.c` compares the
//! GNU/Linux behaviour with glibc itself (`code_generation_cli.rs`); the
//! tests here cover what differs between the C libraries, and the limit on
//! nested handlers.
//!
//! C99: §7.14.1.1, pp. 247-248; PDF pp. 259-260; §7.14.2.1, p. 248;
//! PDF p. 260; §7.20.4.1, p. 315; PDF p. 327.

use super::*;
use crate::backend::interpreter::{
    Limits,
    Trap,
};

const DECLARATIONS: &str = "typedef void (*handler)(int); handler signal(int, handler); int \
                            raise(int); void abort(void); void exit(int); int puts(const char \
                            *);\nstatic int seen; static void count(int s) { seen += s; }\n";

const LINUX: [Target; 2] = [Target::LinuxGnu, Target::LinuxMusl];
const WINDOWS: [Target; 2] = [Target::WindowsGnu, Target::WindowsMsvc];

/// How `main` of `body` after [`DECLARATIONS`] ends on `target`, and what
/// it wrote, in every stage.
fn ends(body: &str, target: Target) -> (Result<Termination, String>, String) {
    ends_within(body, target, Limits::default())
}

/// [`ends`] under the limits `limits`.
fn ends_within(
    body: &str,
    target: Target,
    limits: Limits,
) -> (Result<Termination, String>, String) {
    let source = format!("{DECLARATIONS}{body}");
    let mut results = STAGES.map(|(optimize, profile)| {
        with_module(&source, target, optimize, profile, |module, target| {
            let arena = Bump::new();
            let mut host = DefaultHost::for_target(&arena, target);
            let ended = interpreter::run_main_with_limits(
                module,
                &mut host,
                limits,
                interpreter::MainParameters::Signature,
            )
                .map(|outcome| outcome.termination)
                .map_err(|trap: Trap| trap.display_in(module).to_string());
            (ended, String::from_utf8(host.output().to_vec()).unwrap())
        })
    });
    let first = results[0].clone();
    for (stage, result) in STAGES.iter().zip(&mut results) {
        // A trap names its instruction, which differs between stages.
        if let (Err(_), Err(_)) = (&first.0, &result.0) {
            continue;
        }
        assert_eq!(*result, first, "{target:?} {stage:?}\n{source}");
    }
    first
}

fn returned(status: u128) -> Termination {
    Termination::Returned(Some(RuntimeValue::Int(status)))
}

#[test]
fn handlers_stay_installed_on_linux_and_reset_on_windows() {
    const BODY: &str = "int main(void) {
        if (signal(15, count) != (handler)0) return 1;
        if (raise(15) != 0 || seen != 15) return 2;
        handler previous = signal(15, (handler)1);
        if (raise(15) != 0 || seen != 15) return 3;
        return previous == count ? 10 : previous == (handler)0 ? 20 : 4;
    }";
    for target in LINUX {
        assert_eq!(ends(BODY, target).0, Ok(returned(10)), "{target:?}");
    }
    for target in WINDOWS {
        assert_eq!(ends(BODY, target).0, Ok(returned(20)), "{target:?}");
    }
}

#[test]
fn each_c_library_has_its_own_signals() {
    // SIGUSR1 (10) and a real-time signal exist on Linux only; SIGBREAK
    // (21) is a stop signal there and a handled one in the Universal CRT.
    const BODY: &str = "int main(void) {
        int usr1 = signal(10, count) != (handler)-1, real_time = signal(40, count) != (handler)-1;
        int stop = signal(21, count) != (handler)-1, kill = signal(9, count) != (handler)-1;
        int invalid = raise(100) != 0;
        return usr1 + 2 * real_time + 4 * stop + 8 * kill + 16 * invalid;
    }";
    for target in LINUX {
        assert_eq!(
            ends(BODY, target).0,
            Ok(returned(1 + 2 + 4 + 16)),
            "{target:?}"
        );
    }
    for target in WINDOWS {
        assert_eq!(ends(BODY, target).0, Ok(returned(4 + 16)), "{target:?}");
    }
}

/// glibc keeps signals 32 and 33 and musl 32 to 34: `signal` refuses them
/// with `EINVAL`. `raise (0)` succeeds on Linux, where it only checks that
/// the thread exists, and glibc's `raise` refuses its own two signals.
#[test]
fn each_linux_c_library_keeps_its_own_real_time_signals() {
    const BODY: &str = "int *__errno_location(void);
        int main(void) {
            int refused = 0;
            for (int number = 31; number <= 35; number++) {
                *__errno_location() = 0;
                int failed = signal(number, (handler)1) == (handler)-1;
                if (failed != (*__errno_location() == 22)) return 100;
                refused = refused * 2 + failed;
            }
            return refused;
        }";
    const RAISE: &str = "int *__errno_location(void);
        int main(void) {
            *__errno_location() = 0;
            if (raise(0) != 0 || *__errno_location() != 0) return 1;
            if (sizeof(long) == 4) return 0;
            if (raise(32) != -1 || *__errno_location() != 22) return 2;
            *__errno_location() = 0;
            if (raise(33) != -1 || *__errno_location() != 22) return 3;
            return 0;
        }";
    assert_eq!(ends(BODY, Target::LinuxGnu).0, Ok(returned(0b01100)));
    assert_eq!(ends(BODY, Target::LinuxMusl).0, Ok(returned(0b01110)));
    for target in LINUX {
        assert_eq!(
            ends("int main(void) { return raise(0) + 4; }", target).0,
            Ok(returned(4)),
            "{target:?}"
        );
    }
    assert_eq!(ends(RAISE, Target::LinuxGnu).0, Ok(returned(0)));
    // musl's `raise` sends them, and nothing handles them.
    assert_eq!(
        ends("int main(void) { return raise(33); }", Target::LinuxMusl).0,
        Ok(Termination::Signaled(33))
    );
}

/// The Universal CRT keeps one disposition for `SIGABRT` (22) and
/// `SIGABRT_COMPAT` (6), and calls the handler with the number raised.
#[test]
fn windows_keeps_one_disposition_for_both_abort_signals() {
    const BODY: &str = "static void told(int s) { seen = s; }
        int main(void) {
            if (signal(6, told) != (handler)0) return 79;
            if (signal(22, told) != told) return 80;
            if (raise(6) != 0 || seen != 6) return 81;
            if (signal(22, told) != (handler)0) return 82;
            if (raise(22) != 0 || seen != 22) return 83;
            if (signal(6, (handler)1) != (handler)0) return 84;
            return signal(22, (handler)0) == (handler)1 ? 0 : 85;
        }";
    for target in WINDOWS {
        assert_eq!(ends(BODY, target).0, Ok(returned(0)), "{target:?}");
    }
}

/// A handler that installs itself again (the Universal CRT reset it) and
/// raises its signal nests without bound, as does a `SIGABRT` handler
/// that calls glibc's `abort`, which unblocks the signal. A handler is a
/// frame of the machine like any other, so 20,000 of them nest on this
/// ordinary test thread's stack, and a runaway nest ends at the frame
/// limit.
#[test]
fn handlers_nest_as_frames_up_to_the_frame_limit() {
    const NESTED: &str = "static int depth, limit;
        static void nest(int s) {
            if (++depth == limit) return;
            signal(s, nest);
            if (s == 6 && sizeof(long) == 8) abort(); else raise(s);
        }";
    let nests = |depth: u32, signal: u32, target, limits| {
        let body = format!(
            "{NESTED} int main(void) {{ limit = {depth}; signal({signal}, nest); raise({signal}); \
             return depth == {depth} ? 0 : 7; }}"
        );
        ends_within(&body, target, limits).0
    };
    let shallow = Limits {
        stack_depth: 1000,
        ..Limits::default()
    };
    let overflows = |ended: Result<Termination, String>| {
        ended.is_err_and(|trap| trap.contains("the call stack exceeded its depth limit"))
    };
    for target in WINDOWS {
        assert_eq!(
            nests(20_000, 15, target, Limits::default()),
            Ok(returned(0)),
            "{target:?}"
        );
        assert_eq!(
            nests(999, 15, target, shallow),
            Ok(returned(0)),
            "{target:?}"
        );
        assert!(overflows(nests(0, 15, target, shallow)), "{target:?}");
    }
    // On Linux a handler's own signal is blocked, so `raise` cannot nest
    // it; `abort` can. The innermost handler returns to its `abort`,
    // which ends the program.
    assert_eq!(
        nests(20_000, 6, Target::LinuxGnu, Limits::default()),
        Ok(Termination::Aborted)
    );
    assert!(overflows(nests(0, 6, Target::LinuxGnu, shallow)));
}

/// The signal mask on both Linux C libraries: a blocked signal stays
/// pending at `SIG_DFL`, `__sigsetjmp (env, 1)` saves the mask a `longjmp`
/// restores, and only glibc's function `setjmp` saves it too (musl's is
/// its `_setjmp`).
#[test]
fn jumps_restore_a_saved_signal_mask() {
    const BODY: &str = "typedef struct { long words[32]; } buffer[1];
        int _setjmp(buffer); int setjmp(buffer); int __sigsetjmp(buffer, int);
        void longjmp(buffer, int); void siglongjmp(buffer, int);
        static buffer environment;
        static void jump(int s) { longjmp(environment, s); }
        static void leave(int s) { siglongjmp(environment, s); }
        int main(void) {
            int result = 0;
            signal(10, jump);
            if (_setjmp(environment) == 0) raise(10);
            signal(10, (handler)0);
            raise(10);
            signal(10, (handler)1);
            signal(12, leave);
            if (__sigsetjmp(environment, 1) == 0) raise(12);
            signal(12, count);
            raise(12);
            result += seen == 12;
            seen = 0;
            signal(14, leave);
            if (__sigsetjmp(environment, 0) == 0) raise(14);
            signal(14, count);
            raise(14);
            result += 2 * (seen == 14);
            seen = 0;
            signal(15, jump);
            if (setjmp(environment) == 0) raise(15);
            signal(15, count);
            raise(15);
            return result + 4 * (seen == 15);
        }";
    assert_eq!(ends(BODY, Target::LinuxGnu).0, Ok(returned(1 + 4)));
    assert_eq!(ends(BODY, Target::LinuxMusl).0, Ok(returned(1)));
}

/// A signal a restored mask unblocks is delivered before the jump: at its
/// default disposition it ends the program there.
#[test]
fn a_restored_mask_delivers_what_it_unblocks() {
    const BODY: &str = "typedef struct { long words[32]; } buffer[1];
        int _setjmp(buffer); int __sigsetjmp(buffer, int);
        void longjmp(buffer, int); void siglongjmp(buffer, int);
        static buffer environment, saved;
        static void jump(int s) { longjmp(environment, s); }
        int main(void) {
            if (__sigsetjmp(saved, 1) == 0) {
                signal(15, jump);
                if (_setjmp(environment) == 0) raise(15);
                signal(15, (handler)0);
                raise(15);
                puts(\"pending\");
                siglongjmp(saved, 1);
            }
            return 7;
        }";
    for target in LINUX {
        let (ended, output) = ends(BODY, target);
        assert_eq!(ended, Ok(Termination::Signaled(15)), "{target:?}");
        assert_eq!(output, "pending\n", "{target:?}");
    }
}

/// glibc's `siglongjmp` restores the mask before it jumps, so a handler
/// it unblocks still sees the frames the jump discards; musl's restores it
/// after the jump, where those frames are gone.
#[test]
fn glibc_delivers_what_a_jump_unblocks_before_the_jump() {
    const BODY: &str = "typedef struct { long words[32]; } buffer[1];
        int __sigsetjmp(buffer, int); void siglongjmp(buffer, int);
        static buffer saved;
        static volatile int *observed;
        static void observe(int s) { seen = *observed; }
        static void escape(int s) { signal(s, observe); raise(s); siglongjmp(saved, 1); }
        __attribute__((noinline)) static void interrupted(void) {
            volatile int local = 42; observed = &local; raise(10);
        }
        int main(void) {
            signal(10, escape);
            if (__sigsetjmp(saved, 1) == 0) interrupted();
            return seen;
        }";
    assert_eq!(ends(BODY, Target::LinuxGnu).0, Ok(returned(42)));
    let ended = ends(BODY, Target::LinuxMusl).0;
    assert!(
        ended
            .as_ref()
            .is_err_and(|trap| trap.contains("access to a freed object")),
        "{ended:?}"
    );
}

/// Raising `SIGCONT` discards a pending stop signal and a stop signal a
/// pending `SIGCONT`, blocked and handled as they are; of several signals
/// unblocked at once, those a fault raises synchronously are taken first,
/// and the handler taken last runs first.
#[test]
fn linux_discards_stops_and_takes_synchronous_signals_first() {
    const BODY: &str = "typedef struct { long words[32]; } buffer[1];
        int _setjmp(buffer); int __sigsetjmp(buffer, int);
        void longjmp(buffer, int); void siglongjmp(buffer, int);
        static buffer environment, saved;
        static int order;
        static void jump(int s) { longjmp(environment, s); }
        static void record(int s) { order = order * 100 + s; }
        static void block(int s) {
            signal(s, jump);
            if (_setjmp(environment) == 0) raise(s);
            signal(s, record);
        }
        static int unblock(const int *raised, int count) {
            order = 0;
            if (__sigsetjmp(saved, 1) == 0) {
                for (int index = 0; index < count; index++) block(raised[index]);
                for (int index = 0; index < count; index++) raise(raised[index]);
                siglongjmp(saved, 1);
            }
            return order;
        }
        int main(void) {
            static const int stop_first[] = {20, 18}, continue_first[] = {18, 20};
            static const int mixed[] = {1, 8, 10, 11};
            if (unblock(stop_first, 2) != 18) return 1;
            if (unblock(continue_first, 2) != 20) return 2;
            return unblock(mixed, 4) == 10011108 ? 0 : 3;
        }";
    for target in LINUX {
        assert_eq!(ends(BODY, target).0, Ok(returned(0)), "{target:?}");
    }
}

#[test]
fn default_actions_end_the_program() {
    const TERM: &str = "int main(void) { puts(\"before\"); raise(15); return 7; }";
    const ABRT: &str = "int main(void) { raise(sizeof(long) == 4 ? 22 : 6); return 7; }";
    for target in LINUX {
        let (ended, output) = ends(TERM, target);
        assert_eq!(ended, Ok(Termination::Signaled(15)), "{target:?}");
        assert_eq!(output, "before\n");
        assert_eq!(ends(ABRT, target).0, Ok(Termination::Aborted), "{target:?}");
        // SIGCHLD is ignored by default; SIGTSTP would stop the process.
        assert_eq!(
            ends("int main(void) { return raise(17) + 5; }", target).0,
            Ok(returned(5))
        );
        let stopped = ends("int main(void) { return raise(20); }", target).0;
        assert!(
            stopped
                .as_ref()
                .is_err_and(|trap| trap.contains("a raised signal that stops the process")),
            "{target:?}: {stopped:?}"
        );
    }
    for target in WINDOWS {
        assert_eq!(
            ends(TERM, target).0,
            Ok(Termination::Exited(3)),
            "{target:?}"
        );
        assert_eq!(
            ends(ABRT, target).0,
            Ok(Termination::Exited(3)),
            "{target:?}"
        );
    }
}

#[test]
fn abort_calls_its_handler_and_still_ends_the_program() {
    const BODY: &str = "static void told(int s) { puts(s == 6 || s == 22 ? \"SIGABRT\" : \"?\"); }
        int main(void) { signal(sizeof(long) == 4 ? 22 : 6, told); abort(); }";
    const IGNORED: &str =
        "int main(void) { signal(sizeof(long) == 4 ? 22 : 6, (handler)1); abort(); }";
    const EXITS: &str = "static void leave(int s) { exit(s > 0 ? 9 : 1); }
        int main(void) { signal(sizeof(long) == 4 ? 22 : 6, leave); abort(); }";
    for target in LINUX.into_iter().chain(WINDOWS) {
        let (ended, output) = ends(BODY, target);
        assert_eq!(ended, Ok(Termination::Aborted), "{target:?}");
        assert_eq!(output, "SIGABRT\n", "{target:?}");
        assert_eq!(
            ends(IGNORED, target).0,
            Ok(Termination::Aborted),
            "{target:?}"
        );
        assert_eq!(
            ends(EXITS, target).0,
            Ok(Termination::Exited(9)),
            "{target:?}"
        );
    }
}

#[test]
fn a_handler_may_leave_by_longjmp() {
    const BODY: &str = "typedef struct { long words[40]; } buffer[1];
        int _setjmp(buffer); void longjmp(buffer, int);
        static buffer environment;
        static void jump(int s) { longjmp(environment, s); }
        static int outer(void) { raise(15); return 1; }
        int main(void) {
            signal(15, jump);
            int came = _setjmp(environment);
            if (came == 0) return outer();
            return came == 15 ? 30 : 2;
        }";
    for target in LINUX {
        assert_eq!(ends(BODY, target).0, Ok(returned(30)), "{target:?}");
    }
}

#[test]
fn a_handler_must_be_a_defined_function_taking_the_signal() {
    for (body, message) in [
        (
            "static int wrong(void) { return 0; }
             int main(void) { signal(15, (handler)wrong); return raise(15); }",
            "wrong signature",
        ),
        (
            "int main(void) { signal(15, (handler)exit); return raise(15); }",
            "a signal handler the program does not define",
        ),
    ] {
        let ended = ends(body, Target::LinuxGnu).0;
        assert!(
            ended.as_ref().is_err_and(|trap| trap.contains(message)),
            "{body}: {ended:?}"
        );
    }
}

/// A `siglongjmp` out of a `qsort` comparison is refused as any jump out
/// of one, though the mask it restores unblocks a pending signal: glibc
/// runs its handler before the jump, musl after it, where it would hide
/// the jump.
#[test]
fn a_mask_restoring_jump_out_of_a_comparison_is_refused() {
    const BODY: &str = "typedef struct { long words[32]; } buffer[1];
        int _setjmp(buffer); int __sigsetjmp(buffer, int);
        void longjmp(buffer, int); void siglongjmp(buffer, int);
        void qsort(void *, unsigned long, unsigned long, int (*)(const void *, const void *));
        static buffer environment, saved;
        static void jump(int s) { longjmp(environment, s); }
        static int order(const void *a, const void *b) { siglongjmp(saved, 1); return 0; }
        int main(void) {
            int values[2] = {2, 1};
            if (__sigsetjmp(saved, 1) == 0) {
                signal(15, jump);
                if (_setjmp(environment) == 0) raise(15);
                signal(15, count);
                raise(15);
                qsort(values, 2, sizeof values[0], order);
            }
            return seen;
        }";
    for target in LINUX {
        let ended = ends(BODY, target).0;
        assert!(
            ended
                .as_ref()
                .is_err_and(|trap| trap.contains("a longjmp out of a qsort")),
            "{target:?}: {ended:?}"
        );
    }
}
