//! What an option of GCC's `optimize` attribute or `#pragma GCC optimize`
//! asks of a function: an optimization level, an option that only changes
//! how fast or small its code is, which bcc may leave alone, or one that
//! changes what the program means (`wrapv`, `fast-math`, `no-builtin`,
//! `Ofast`), which bcc has no per-function mechanism for and refuses by
//! name. GCC reads an option that starts with `-` as written, one that
//! starts with `O` as `-O...`, and any other as `-f...`
//! (`parse_optimize_options` in `c-family/c-common.cc`). An `-f` option
//! that is not in [`PERFORMANCE`] counts as one that changes the meaning,
//! so that nothing uncertain is accepted.
//! GNU extension: GCC manual, "Common Function Attributes", `optimize`, and
//! "Function Specific Option Pragmas".

/// An option of GCC's `optimize` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptimizeOption {
    /// `-O`, `-O0` to `-O3`, `-Os`, `-Oz` or `-Og`: whether it optimizes,
    /// and whether for size, as `__OPTIMIZE__` and `__OPTIMIZE_SIZE__` say.
    Level { optimize: bool, size: bool },
    /// An option that changes only how fast or small the code is.
    Performance,
    /// `trapping-math` (true) or `no-trapping-math`: whether floating
    /// operations keep the exceptions they raise. Code that keeps them is
    /// correct where they may be dropped, so only turning them on where the
    /// command line drops them changes what bcc must compile.
    TrappingMath(bool),
    /// An option that changes what the program means, or one bcc does not
    /// know to change nothing.
    Meaning,
}

/// The `-f` options, without `no-` and any `=` value, that change only how
/// fast or small code is. `strict-aliasing` is among them: bcc does no
/// type-based alias analysis, so a program means under it what it means
/// under `-fno-strict-aliasing`.
const PERFORMANCE: &[&str] = &[
    "align-functions",
    "align-jumps",
    "align-labels",
    "align-loops",
    "caller-saves",
    "code-hoisting",
    "crossjumping",
    "cse-follow-jumps",
    "expensive-optimizations",
    "gcse",
    "guess-branch-probability",
    "hoist-adjacent-loads",
    "if-conversion",
    "if-conversion2",
    "inline",
    "inline-functions",
    "inline-functions-called-once",
    "inline-small-functions",
    "ipa-cp",
    "ipa-icf",
    "ipa-ra",
    "ipa-sra",
    "ivopts",
    "omit-frame-pointer",
    "optimize-sibling-calls",
    "peel-loops",
    "peephole",
    "peephole2",
    "predictive-commoning",
    "prefetch-loop-arrays",
    "rename-registers",
    "reorder-blocks",
    "schedule-insns",
    "schedule-insns2",
    "split-loops",
    "strict-aliasing",
    "tree-ccp",
    "tree-dce",
    "tree-dse",
    "tree-loop-optimize",
    "tree-loop-vectorize",
    "tree-partial-pre",
    "tree-pre",
    "tree-pta",
    "tree-slp-vectorize",
    "tree-sra",
    "tree-tail-merge",
    "tree-ter",
    "tree-vectorize",
    "tree-vrp",
    "unroll-all-loops",
    "unroll-loops",
    "unswitch-loops",
    "vect-cost-model",
    "web",
];

/// Whether bcc refuses the option `text` of an `optimize` attribute
/// (`pragma` false) or `#pragma GCC optimize` (true) under `configuration`:
/// one that changes what the program means, turns on floating exceptions
/// the command line drops, or, in the pragma, which also redefines the
/// optimization macros, a level other than the command line's.
pub(crate) fn refuses_optimize_option(
    text: &str,
    pragma: bool,
    configuration: super::CompilerConfiguration,
) -> bool {
    match optimize_option(text) {
        | OptimizeOption::Meaning => true,
        | OptimizeOption::Level { optimize, size } =>
            pragma && (optimize, size) != configuration.optimization(),
        | OptimizeOption::Performance | OptimizeOption::TrappingMath(false) => false,
        | OptimizeOption::TrappingMath(true) =>
            configuration.relaxes_floating_point(super::RelaxedFloatingPoint::NoTrappingMath),
    }
}

/// What GCC reads `text`, one option of an `optimize` list, as.
fn optimize_option(text: &str) -> OptimizeOption {
    let text = text.trim();
    let option = text.strip_prefix('-').unwrap_or(text);
    if let Some(level) = option.strip_prefix('O') {
        return match level {
            | "0" => OptimizeOption::Level {
                optimize: false,
                size:     false,
            },
            | "" | "1" | "2" | "3" | "g" => OptimizeOption::Level {
                optimize: true,
                size:     false,
            },
            | "s" | "z" => OptimizeOption::Level {
                optimize: true,
                size:     true,
            },
            // `-Ofast` turns on `-ffast-math`.
            | _ => OptimizeOption::Meaning,
        };
    }
    let name = if text.starts_with('-') {
        match option.strip_prefix('f') {
            | Some(name) => name,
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
    if PERFORMANCE.contains(&name) {
        OptimizeOption::Performance
    } else {
        OptimizeOption::Meaning
    }
}

#[cfg(test)]
mod tests {
    use super::{
        OptimizeOption as O,
        optimize_option,
    };

    #[test]
    fn options_read_as_gcc_reads_them() {
        assert_eq!(
            optimize_option("O0"),
            O::Level {
                optimize: false,
                size:     false,
            }
        );
        assert_eq!(
            optimize_option("-Os"),
            O::Level {
                optimize: true,
                size:     true,
            }
        );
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
        ] {
            assert_eq!(
                optimize_option(performance),
                O::Performance,
                "{performance}"
            );
        }
    }
}
