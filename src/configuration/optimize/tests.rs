use super::{
    OptimizeLevel,
    read_optimize_list,
};
use crate::configuration::{
    CompilerConfiguration,
    CompilerIdentity,
    FloatingPointGroup,
    RelaxedFloatingPoint,
};

/// GCC's identity with its default options.
fn gcc() -> CompilerConfiguration {
    CompilerConfiguration::default().with_compiler_identity(CompilerIdentity::Gcc)
}

/// `(refused, ignored)` for the lists `texts` read under `command_line`,
/// starting from the command line's options.
fn verdict<'a>(
    texts: &[&'a str],
    command_line: CompilerConfiguration,
) -> (Option<&'a str>, Option<&'a str>) {
    let list = read_optimize_list(texts.iter().copied(), command_line, command_line);
    (list.refused, list.ignored)
}

#[test]
fn levels_read_as_gcc_reads_them() {
    let level = |texts: &[&str]| read_optimize_list(texts.iter().copied(), gcc(), gcc()).level;
    let at = |optimize, size| Some(OptimizeLevel { optimize, size });
    assert_eq!(level(&["O0"]), at(false, false));
    assert_eq!(level(&["-Os"]), at(true, true));
    assert_eq!(level(&["3"]), at(true, false));
    assert_eq!(level(&["0"]), at(false, false));
    assert_eq!(level(&["Ofast"]), at(true, false));
    assert_eq!(level(&["O0,unroll-loops,O3"]), at(true, false));
    assert_eq!(level(&["unroll-loops"]), None);
}

/// Options that only permit more than GCC's defaults are accepted and
/// ignored, as compiling without the permission is one of the executions
/// they allow.
#[test]
fn permissions_are_ignored() {
    for option in [
        "Ofast",
        "-Ofast",
        "fast-math",
        "-ffast-math",
        "unsafe-math-optimizations",
        "finite-math-only",
        "no-signed-zeros",
        "no-trapping-math",
        "associative-math",
        "reciprocal-math",
        "no-math-errno",
        "cx-limited-range",
        "cx-fortran-rules",
        "fp-contract=fast",
        "allow-store-data-races",
        "no-semantic-interposition",
    ] {
        assert_eq!(verdict(&[option], gcc()), (None, Some(option)), "{option}");
    }
}

/// Options bcc's output meets as it is, or that change only speed, are
/// honored silently.
#[test]
fn met_options_and_performance_are_silent() {
    for option in [
        "O2",
        "unroll-loops",
        "-fno-inline",
        "no-strict-aliasing",
        "strict-aliasing",
        "float-store",
        "strict-overflow",
        "no-wrapv",
        "no-trapv",
        "trapping-math",
        "math-errno",
        "signed-zeros",
        "no-fast-math",
        "no-signaling-nans",
        "no-rounding-math",
        "excess-precision=standard",
        "excess-precision=fast",
        "fp-contract=off",
        "builtin",
        "delete-null-pointer-checks",
        "isolate-erroneous-paths-dereference",
        "no-exceptions",
        " tree-vectorize",
    ] {
        assert_eq!(verdict(&[option], gcc()), (None, None), "{option}");
    }
}

/// Options a function may rely on that ask for more than the command line
/// gives are refused by name.
#[test]
fn reliances_are_refused() {
    for option in [
        "wrapv",
        "-ftrapv",
        "no-strict-overflow",
        "wrapv-pointer",
        "no-builtin",
        "no-builtin-memcpy",
        "no-delete-null-pointer-checks",
        "single-precision-constant",
        "semantic-interposition",
        "signaling-nans",
        "rounding-math",
        "exceptions",
        "non-call-exceptions",
        "excess-precision=16",
        "-mavx2",
        "-Wall",
        "Oweird",
    ] {
        assert_eq!(verdict(&[option], gcc()).0, Some(option), "{option}");
    }
}

/// What the command line gives up, a function's options may ask back:
/// that is refused, and what it gives is honored.
#[test]
fn the_command_line_decides_which_side_an_option_falls_on() {
    let fast = FloatingPointGroup::Fast.apply(gcc(), true);
    assert_eq!(verdict(&["math-errno"], fast), (Some("math-errno"), None));
    assert_eq!(
        verdict(&["no-fast-math"], fast),
        (Some("no-fast-math"), None)
    );
    assert_eq!(verdict(&["fast-math"], fast), (None, None));
    assert_eq!(verdict(&["no-math-errno"], fast), (None, None));
    let no_traps = gcc().with_relaxed_floating_point(RelaxedFloatingPoint::NoTrappingMath, true);
    assert_eq!(
        verdict(&["trapping-math"], no_traps),
        (Some("trapping-math"), None)
    );
    let wrapping = gcc().with_wrapv(true);
    assert_eq!(verdict(&["wrapv"], wrapping), (None, None));
    assert_eq!(verdict(&["no-wrapv"], wrapping), (None, Some("no-wrapv")));
    let rounding = gcc().with_rounding_math(true);
    assert_eq!(verdict(&["rounding-math"], rounding), (None, None));
}

/// A later option of the same lists takes an earlier one back, and the
/// option named is the one that left the difference.
#[test]
fn lists_read_in_order() {
    assert_eq!(verdict(&["fast-math", "no-fast-math"], gcc()), (None, None));
    assert_eq!(
        verdict(&["O3", "fast-math"], gcc()),
        (None, Some("fast-math"))
    );
    assert_eq!(
        verdict(&["no-math-errno,wrapv"], gcc()),
        (Some("wrapv"), Some("no-math-errno"))
    );
    // A pragma's options in force before it are no option of its own.
    let relaxed = read_optimize_list(["fast-math"], gcc(), gcc()).options;
    let after = read_optimize_list(["O2"], relaxed, gcc());
    assert_eq!((after.refused, after.ignored), (None, None));
    assert!(after.options.finite_math_only());
}
