//! `signal`, `raise` and `abort` in the interpreter, on each target's C
//! library: glibc and musl keep a handler installed and block its signal
//! while it runs; the Universal CRT has six signals, resets a handler to
//! `SIG_DFL` before calling it, and ends the program with status 3 by
//! default. `tests/fixtures/programs/signal_handlers.c` compares the
//! GNU/Linux behaviour with glibc itself (`code_generation_cli.rs`).
//!
//! C99: §7.14.1.1, pp. 247-248; PDF pp. 259-260; §7.14.2.1, p. 248;
//! PDF p. 260; §7.20.4.1, p. 315; PDF p. 327.

use super::*;
use crate::backend::interpreter::Trap;

const DECLARATIONS: &str = "typedef void (*handler)(int); handler signal(int, handler); int \
                            raise(int); void abort(void); void exit(int); int puts(const char \
                            *);\nstatic int seen; static void count(int s) { seen += s; }\n";

const LINUX: [Target; 2] = [Target::LinuxGnu, Target::LinuxMusl];
const WINDOWS: [Target; 2] = [Target::WindowsGnu, Target::WindowsMsvc];

/// How `main` of `body` after [`DECLARATIONS`] ends on `target`, and what
/// it wrote, in every stage.
fn ends(body: &str, target: Target) -> (Result<Termination, String>, String) {
    let source = format!("{DECLARATIONS}{body}");
    let mut results = STAGES.map(|(optimize, profile)| {
        with_module(&source, target, optimize, profile, |module, target| {
            let arena = Bump::new();
            let mut host = DefaultHost::for_target(&arena, target);
            let ended = interpreter::run_main(module, &mut host)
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
