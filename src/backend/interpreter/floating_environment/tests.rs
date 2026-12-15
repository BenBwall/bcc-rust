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
