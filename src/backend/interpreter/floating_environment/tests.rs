//! The rounding mode a constant mode's bracket installs, with and without
//! a kept environment, and what the interpreter says on a host that keeps
//! none.

use std::fmt::Write as _;

use super::*;
use crate::util::bump::{
    ArenaString,
    Bump,
};

/// `unsupported`'s message.
fn message(arena: &Bump, unsupported: Unsupported) -> &str {
    let mut text = ArenaString::new_in(arena);
    write!(text, "{unsupported}").unwrap();
    text.into_str()
}

#[test]
fn without_a_kept_environment_only_to_nearest_is_installed() {
    // No session: as on a host other than x86-64, or before a program runs.
    assert_eq!(current(), None);
    assert_eq!(set_flt_rounds(1), Ok(()));
    assert_eq!(flt_rounds(), 1);
    for mode in [0, 2, 3, 7] {
        assert_eq!(
            set_flt_rounds(mode),
            Err(Fault::Unsupported(Unsupported::ConstantRounding)),
            "{mode}"
        );
    }
    assert_eq!(flt_rounds(), 1);
}

#[test]
fn a_kept_environment_takes_each_mode_and_keeps_its_flags() {
    let _session = Session::kept(State {
        rounding: 0,
        flags:    0x20,
        unknown:  None,
    });
    // `FLT_ROUNDS` numbering to x86's rounding control and back.
    for (mode, control) in [(0, 3), (1, 0), (2, 2), (3, 1)] {
        assert_eq!(set_flt_rounds(mode), Ok(()));
        let state = current().unwrap();
        assert_eq!((state.rounding, state.flags), (control, 0x20), "{mode}");
        assert_eq!(u128::from(flt_rounds()), mode);
    }
    assert_eq!(
        set_flt_rounds(4),
        Err(Fault::Unsupported(Unsupported::ConstantRounding))
    );
}

#[test]
fn refusals_on_a_host_that_keeps_no_environment_say_why() {
    let fesetround = super::super::host::FLOATING_ENVIRONMENT
        .iter()
        .position(|name| *name == "fesetround")
        .and_then(|index| u8::try_from(index).ok())
        .unwrap();
    let arena = Bump::new();
    let text = message(&arena, Unsupported::HostFloatingEnvironment(fesetround));
    assert!(
        text.starts_with("fesetround, of the floating-point environment")
            && text.contains("only on an x86-64 host"),
        "{text}"
    );
    let text = message(&arena, Unsupported::ConstantRounding);
    assert!(
        text.contains("#pragma STDC FENV_ROUND") && text.contains("only on an x86-64 host"),
        "{text}"
    );
    assert_eq!(
        host_keeps_environment(),
        cfg!(all(target_arch = "x86_64", feature = "native"))
    );
}

/// A host C library call runs in the program's rounding mode and raises its
/// flags there, in an optimized build too. Each closure calls the library
/// directly on a constant it holds: [`hardware::on_program`] must hide what
/// the closure holds from the optimizer, which otherwise folds the call in
/// the default mode (`rint` of 2.5 gives 2, and raises nothing), as it did
/// with the blocks given other operands. The interpreter's calls go through
/// function pointers too, which this test leaves out to stay sensitive.
#[cfg(all(target_arch = "x86_64", feature = "native"))]
#[test]
fn library_calls_run_in_the_programs_mode() {
    unsafe extern "C" {
        fn rint(x: f64) -> f64;
        fn nearbyint(x: f64) -> f64;
        fn lrint(x: f64) -> std::ffi::c_long;
    }
    const INEXACT: u8 = 0x20;
    // x86's rounding control for "upward".
    let upward = State {
        rounding: 2,
        flags:    0,
        unknown:  None,
    };
    let _session = Session::kept(upward);
    let half = 2.5_f64;
    // SAFETY: `rint` takes and returns a double.
    let rounded = on_program(move || unsafe { rint(half) });
    assert_eq!(rounded.to_bits(), 3.0_f64.to_bits(), "rint(2.5) upward");
    assert_eq!(
        current().unwrap().flags & INEXACT,
        INEXACT,
        "rint raises inexact"
    );
    set(upward);
    // SAFETY: As above.
    let rounded = on_program(move || unsafe { nearbyint(half) });
    assert_eq!(
        rounded.to_bits(),
        3.0_f64.to_bits(),
        "nearbyint(2.5) upward"
    );
    assert_eq!(
        current().unwrap().flags & INEXACT,
        0,
        "nearbyint raises nothing"
    );
    // SAFETY: As above; `lrint` returns a long.
    let rounded = on_program(move || unsafe { lrint(half) });
    assert_eq!(rounded, 3, "lrint(2.5) upward");
    // 0.3 lies between two doubles; to nearest gives the lower. glibc's
    // `strtod` rounds in the current mode; the Windows C libraries' round
    // to nearest in any mode, so there the result would say nothing of
    // where the call ran.
    if cfg!(all(target_os = "linux", target_env = "gnu")) {
        let text = b"0.3\0";
        let (parsed, read) = on_program(move || crate::float_parsing::host_strtod(text));
        assert_eq!(
            (parsed.to_bits(), read),
            (0x3FD3_3333_3333_3334, 3),
            "strtod upward"
        );
        // The host's own mode came back: to nearest.
        let (parsed, _) = crate::float_parsing::host_strtod(text);
        assert_eq!(
            parsed.to_bits(),
            0x3FD3_3333_3333_3333,
            "strtod on the host"
        );
    }
}
