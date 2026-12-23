use super::{
    FunctionRequest,
    GccIgnored,
    GccOptions,
    OptimizeLevel,
    gcc_ignored_option,
    read_optimize_list,
};
use crate::{
    configuration::{
        CompilerConfiguration,
        CompilerIdentity,
        FloatingPointGroup,
        RelaxedFloatingPoint,
    },
    target::{
        StackProtector,
        Target,
    },
};

/// GCC's identity with its default options.
fn gcc() -> CompilerConfiguration {
    CompilerConfiguration::default()
        .with_compiler_identity(CompilerIdentity::Gcc)
        .with_target(Target::LinuxGnu)
}

/// `(refused, ignored)` for the lists `texts` read under `command_line`,
/// starting from the command line's options.
fn verdict<'a>(
    texts: &[&'a str],
    command_line: CompilerConfiguration,
) -> (Option<&'a str>, Option<&'a str>) {
    let list = read_optimize_list(texts, GccOptions::command_line(command_line), command_line);
    (list.refused, list.ignored)
}

#[test]
fn levels_read_as_gcc_reads_them() {
    let level = |texts: &[&str]| {
        read_optimize_list(texts, GccOptions::command_line(gcc()), gcc())
            .gcc
            .level
    };
    let at = |optimize, size, fast| OptimizeLevel {
        optimize,
        size,
        fast,
    };
    assert_eq!(level(&["O0"]), at(false, false, false));
    assert_eq!(level(&["-Os"]), at(true, true, false));
    assert_eq!(level(&["3"]), at(true, false, false));
    assert_eq!(level(&["0"]), at(false, false, false));
    assert_eq!(level(&["Ofast"]), at(true, false, true));
    assert_eq!(level(&["O0,unroll-loops,O3"]), at(true, false, false));
    assert_eq!(level(&["unroll-loops"]), at(false, false, false));
}

/// A level resets `-ffast-math` to what it implies, as GCC's
/// `default_options_optimization` does, but the command line's own
/// floating options come back after it.
#[test]
fn a_level_resets_fast_math_but_not_the_command_lines() {
    let after = |base: GccOptions, texts: &[&str], command_line| {
        read_optimize_list(texts, base, command_line).gcc
    };
    let fast = after(GccOptions::command_line(gcc()), &["Ofast"], gcc());
    assert!(fast.options.finite_math_only());
    assert!(!after(fast, &["O0"], gcc()).options.finite_math_only());
    // `-Ofast` stays the level, and keeps fast math; `-ffast-math` alone
    // is reset by the next list.
    assert!(
        after(fast, &["no-math-errno"], gcc())
            .options
            .finite_math_only()
    );
    let relaxed = after(GccOptions::command_line(gcc()), &["fast-math"], gcc());
    assert!(relaxed.options.finite_math_only());
    assert!(
        !after(relaxed, &["no-math-errno"], gcc())
            .options
            .finite_math_only()
    );
    let explicit = gcc().with_explicit_floating(super::floating_options_set(
        |options| FloatingPointGroup::Fast.apply(options, false),
        gcc(),
    ));
    let held = after(GccOptions::command_line(explicit), &["Ofast"], explicit);
    assert!(!held.options.finite_math_only());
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
        "omit-frame-pointer",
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
        "delete-null-pointer-checks",
        "isolate-erroneous-paths-dereference",
        "no-exceptions",
        " tree-vectorize",
        "no-pack-struct",
        "no-short-enums",
        "no-strict-volatile-bitfields",
        "no-stack-protector",
        "align-functions",
        "no-align-functions",
        "patchable-function-entry=0",
        "no-harden-compares",
        "unwind-tables",
    ] {
        assert_eq!(verdict(&[option], gcc()), (None, None), "{option}");
    }
}

/// An option a function may rely on, or whose effect a program can
/// observe, that bcc does not give is refused by name.
#[test]
fn reliances_and_observable_options_are_refused() {
    for option in [
        "wrapv",
        "-ftrapv",
        "wrapv-pointer",
        "no-delete-null-pointer-checks",
        "single-precision-constant",
        "semantic-interposition",
        "signaling-nans",
        "rounding-math",
        "exceptions",
        "non-call-exceptions",
        "excess-precision=16",
        "pack-struct",
        "pack-struct=2",
        "short-enums",
        "short-wchar",
        "reg-struct-return",
        "strict-volatile-bitfields",
        "stack-protector-all",
        "no-omit-frame-pointer",
        "stack-clash-protection",
        "stack-check",
        "patchable-function-entry=5",
        "harden-compares",
        "trivial-auto-var-init=zero",
        "Oweird",
    ] {
        assert_eq!(verdict(&[option], gcc()).0, Some(option), "{option}");
    }
}

/// GCC ignores every option that is no optimization option, with its own
/// warning; bcc ignores it too, refusing nothing.
#[test]
fn options_gcc_ignores_are_ignored() {
    for option in [
        "no-strict-overflow",
        "strict-overflow",
        "no-builtin",
        "no-builtin-memcpy",
        "-mavx2",
        "-Wall",
        "-g",
        "no-stack-protector-all",
        "no-such-option",
    ] {
        assert_eq!(verdict(&[option], gcc()), (None, None), "{option}");
        assert_eq!(
            gcc_ignored_option(option).map(|(ignored, _)| ignored),
            Some(GccIgnored::Bad),
            "{option}"
        );
    }
    assert_eq!(
        gcc_ignored_option("no-strict-overflow"),
        Some((GccIgnored::Bad, ("-f", "no-strict-overflow")))
    );
    assert_eq!(
        gcc_ignored_option("-mavx2"),
        Some((GccIgnored::Bad, ("", "-mavx2")))
    );
    assert_eq!(
        gcc_ignored_option("rtti"),
        Some((GccIgnored::OtherLanguage("C++/D/ObjC++"), ("-f", "rtti")))
    );
    for option in [
        "O3",
        "-Ofast",
        "2",
        "fast-math",
        "-fwrapv",
        "align-functions=32",
    ] {
        assert_eq!(gcc_ignored_option(option), None, "{option}");
    }
}

/// Protection bcc gives per function is honored through the function's
/// attributes, where the command line protects some functions.
#[test]
fn protection_is_requested_per_function() {
    let request = |texts: &[&str], command_line| {
        read_optimize_list(texts, GccOptions::command_line(command_line), command_line).request
    };
    let mut code = gcc().code_options();
    code.hardening.stack_protector = StackProtector::Basic;
    let protected = gcc().with_code_options(code);
    assert_eq!(verdict(&["stack-protector-all"], protected), (None, None));
    assert_eq!(
        request(&["stack-protector-all"], protected),
        FunctionRequest {
            stack_protector: Some(true),
            alignment:       0,
        }
    );
    assert_eq!(
        request(&["no-stack-protector"], protected).stack_protector,
        Some(false)
    );
    // GCC guards only `stack_protect` functions under `-explicit`.
    assert_eq!(
        verdict(&["stack-protector-explicit"], protected).0,
        Some("stack-protector-explicit")
    );
    let mut explicit = gcc().code_options();
    explicit.hardening.stack_protector = StackProtector::Explicit;
    let explicit = gcc().with_code_options(explicit);
    assert_eq!(
        verdict(&["stack-protector-explicit"], explicit),
        (None, None)
    );
    assert_eq!(request(&["align-functions=24"], gcc()).alignment, 32);
    assert_eq!(request(&["min-function-alignment=16"], gcc()).alignment, 16);
}

/// What the command line gives up, a function's options may ask back:
/// that is refused, and what it gives is honored.
#[test]
fn the_command_line_decides_which_side_an_option_falls_on() {
    // `-ffast-math` on the command line, as the CLI records it.
    let fast = FloatingPointGroup::Fast
        .apply(gcc(), true)
        .with_explicit_floating(super::floating_options_set(
            |options| FloatingPointGroup::Fast.apply(options, true),
            gcc(),
        ));
    assert_eq!(verdict(&["math-errno"], fast), (Some("math-errno"), None));
    assert_eq!(
        verdict(&["no-fast-math"], fast),
        (Some("no-fast-math"), None)
    );
    assert_eq!(verdict(&["fast-math"], fast), (None, None));
    assert_eq!(verdict(&["no-math-errno"], fast), (None, None));
    let no_traps = gcc()
        .with_relaxed_floating_point(RelaxedFloatingPoint::NoTrappingMath, true)
        .with_explicit_floating(u32::from(RelaxedFloatingPoint::NoTrappingMath.bit()));
    assert_eq!(
        verdict(&["trapping-math"], no_traps),
        (Some("trapping-math"), None)
    );
    let wrapping = gcc().with_wrapv(true);
    assert_eq!(verdict(&["wrapv"], wrapping), (None, None));
    assert_eq!(verdict(&["no-wrapv"], wrapping), (None, Some("no-wrapv")));
    let rounding = gcc().with_rounding_math(true);
    assert_eq!(verdict(&["rounding-math"], rounding), (None, None));
    assert_eq!(
        verdict(&["short-enums"], gcc().with_short_enums(true)),
        (None, None)
    );
    assert_eq!(
        verdict(&["no-short-enums"], gcc().with_short_enums(true)).0,
        Some("no-short-enums")
    );
    assert_eq!(
        verdict(&["pack-struct"], gcc().with_pack_structures(true)),
        (None, None)
    );
}

/// A later option of the same lists takes an earlier one back, and the
/// option named is the one that left the difference.
#[test]
fn lists_read_in_order() {
    assert_eq!(verdict(&["fast-math", "no-fast-math"], gcc()), (None, None));
    assert_eq!(verdict(&["wrapv", "no-wrapv"], gcc()), (None, None));
    assert_eq!(
        verdict(&["O3", "fast-math"], gcc()),
        (None, Some("fast-math"))
    );
    assert_eq!(
        verdict(&["no-math-errno,wrapv"], gcc()),
        (Some("wrapv"), Some("no-math-errno"))
    );
    // A pragma's options in force before it are no option of its own.
    let relaxed = read_optimize_list(&["fast-math"], GccOptions::command_line(gcc()), gcc()).gcc;
    let after = read_optimize_list(&["no-math-errno"], relaxed, gcc());
    assert_eq!(
        (after.refused, after.ignored),
        (None, Some("no-math-errno"))
    );
}
