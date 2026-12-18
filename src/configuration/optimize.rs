//! What GCC's `optimize` attribute and `#pragma GCC optimize` ask of a
//! function: an optimization level, an option that only changes how fast or
//! small its code is, which bcc may leave alone, or one that would change
//! what the program means if honored (`wrapv`, `fast-math`, `no-builtin`,
//! `Ofast`, any `-m` option), which bcc has no per-function mechanism for
//! and refuses by name. GCC reads a list's options in order, an option that
//! starts with `-` as written, one that starts with `O` as `-O...`, a number
//! as `-O` of it, and any other as `-f...` (`parse_optimize_options` in
//! `c-family/c-common.cc`); the last level wins.
//! GNU extension: GCC manual, "Common Function Attributes", `optimize`, and
//! "Function Specific Option Pragmas".

/// An option of GCC's `optimize` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptimizeOption {
    /// `-O`, `-O0` to `-O3`, `-Os`, `-Oz` or `-Og`, or a number: whether it
    /// optimizes, and whether for size, as `__OPTIMIZE__` and
    /// `__OPTIMIZE_SIZE__` say.
    Level(OptimizeLevel),
    /// An option that changes only how fast or small the code is.
    Performance,
    /// `trapping-math` (true) or `no-trapping-math`: whether floating
    /// operations keep the exceptions they raise. Code that keeps them is
    /// correct where they may be dropped, so only turning them on where the
    /// command line drops them changes what bcc must compile.
    TrappingMath(bool),
    /// An option that changes what the program means if honored.
    Meaning,
}

/// An optimization level, as the macros GCC defines for it read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OptimizeLevel {
    /// `__OPTIMIZE__`.
    pub(crate) optimize: bool,
    /// `__OPTIMIZE_SIZE__`.
    pub(crate) size:     bool,
}

/// The `-f` options, without `no-` and any `=` value, that would change
/// what a program means if honored: the floating-point model, the
/// arithmetic of signed overflow and of pointers, the library functions the
/// compiler may assume, null pointer accesses, exceptions, and data races.
/// Every other `-f` option changes only how fast or small the code is.
/// `strict-aliasing` is not among them: bcc does no type-based alias
/// analysis, so a program means under it what it means under
/// `-fno-strict-aliasing`.
const MEANING: &[&str] = &[
    "allow-store-data-races",
    "associative-math",
    "builtin",
    "cx-fortran-rules",
    "cx-limited-range",
    "delete-null-pointer-checks",
    "exceptions",
    "excess-precision",
    "fast-math",
    "finite-math-only",
    "float-store",
    "fp-contract",
    "isolate-erroneous-paths-attribute",
    "isolate-erroneous-paths-dereference",
    "math-errno",
    "non-call-exceptions",
    "permitted-flt-eval-methods",
    "protect-parens",
    "reciprocal-math",
    "rounding-math",
    "semantic-interposition",
    "signaling-nans",
    "signed-zeros",
    "single-precision-constant",
    "trapv",
    "unsafe-math-optimizations",
    "wrapv",
    "wrapv-pointer",
];

/// The option of an `optimize` list `text` that bcc refuses under
/// `configuration`, if any: one that changes what the program means, or
/// turns on floating exceptions the command line drops.
pub(crate) fn refused_optimize_option(
    text: &str,
    configuration: super::CompilerConfiguration,
) -> Option<&str> {
    text.split(',')
        .find(|option| match optimize_option(option) {
            | OptimizeOption::Meaning => true,
            | OptimizeOption::Level(_)
            | OptimizeOption::Performance
            | OptimizeOption::TrappingMath(false) => false,
            | OptimizeOption::TrappingMath(true) =>
                configuration.relaxes_floating_point(super::RelaxedFloatingPoint::NoTrappingMath),
        })
}

/// The level an `optimize` list `text` leaves: its last, if it names one.
pub(crate) fn optimize_list_level(text: &str) -> Option<OptimizeLevel> {
    text.split(',')
        .filter_map(|option| match optimize_option(option) {
            | OptimizeOption::Level(level) => Some(level),
            | _ => None,
        })
        .last()
}

/// What GCC reads `text`, one option of an `optimize` list, as.
fn optimize_option(text: &str) -> OptimizeOption {
    let text = text.trim();
    let level = |optimize, size| OptimizeOption::Level(OptimizeLevel { optimize, size });
    if text
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_digit())
    {
        return level(text != "0", false);
    }
    let option = text.strip_prefix('-').unwrap_or(text);
    if let Some(rest) = option.strip_prefix('O') {
        return match rest {
            | "0" => level(false, false),
            | "s" | "z" => level(true, true),
            | "" | "g" => level(true, false),
            | _ if rest.bytes().all(|byte| byte.is_ascii_digit()) => level(true, false),
            // `-Ofast` turns on `-ffast-math`.
            | _ => OptimizeOption::Meaning,
        };
    }
    let name = if text.starts_with('-') {
        match option.strip_prefix('f') {
            | Some(name) => name,
            // `-m`, `-W` and the rest are no optimization options.
            | None => return OptimizeOption::Meaning,
        }
    } else {
        option
    };
    if name == "trapping-math" || name == "no-trapping-math" {
        return OptimizeOption::TrappingMath(name == "trapping-math");
    }
    let name = name.strip_prefix("no-").unwrap_or(name);
    let name = name.split_once('=').map_or(name, |(name, _)| name);
    if MEANING.contains(&name) || name.starts_with("builtin-") {
        OptimizeOption::Meaning
    } else {
        OptimizeOption::Performance
    }
}

#[cfg(test)]
mod tests {
    use super::{
        OptimizeLevel,
        OptimizeOption as O,
        optimize_list_level,
        optimize_option,
    };

    #[test]
    fn options_read_as_gcc_reads_them() {
        let level = |optimize, size| O::Level(OptimizeLevel { optimize, size });
        assert_eq!(optimize_option("O0"), level(false, false));
        assert_eq!(optimize_option("-Os"), level(true, true));
        assert_eq!(optimize_option("3"), level(true, false));
        assert_eq!(optimize_option("0"), level(false, false));
        assert_eq!(optimize_option("Ofast"), O::Meaning);
        assert_eq!(optimize_option("trapping-math"), O::TrappingMath(true));
        assert_eq!(
            optimize_option("-fno-trapping-math"),
            O::TrappingMath(false)
        );
        for meaning in [
            "wrapv",
            "-ftrapv",
            "fast-math",
            "unsafe-math-optimizations",
            "no-builtin",
            "no-builtin-memcpy",
            "-mavx2",
            "finite-math-only",
            "fp-contract=fast",
        ] {
            assert_eq!(optimize_option(meaning), O::Meaning, "{meaning}");
        }
        for performance in [
            "unroll-loops",
            "-fno-inline",
            "no-strict-aliasing",
            "align-functions=32",
            " tree-vectorize",
            "gcse-after-reload",
        ] {
            assert_eq!(
                optimize_option(performance),
                O::Performance,
                "{performance}"
            );
        }
        assert_eq!(
            optimize_list_level("O0,unroll-loops,O3"),
            Some(OptimizeLevel {
                optimize: true,
                size:     false,
            })
        );
        assert_eq!(optimize_list_level("unroll-loops"), None);
    }
}
