//! What GCC's `optimize` attribute and `#pragma GCC optimize` ask of a
//! function, and what bcc does with it. bcc has no per-function options:
//! every function is compiled with the command line's. So each list is
//! applied to the options in force before it ([`read_optimize_list`]), and
//! the result is compared with the command line's:
//!
//! - an optimization level, or an option that changes only how fast or small
//!   the code is, is honored as far as anything can tell;
//! - an option bcc's output already meets (`no-strict-aliasing`: bcc makes no
//!   type-based aliasing assumption) is honored as it is;
//! - an option that only permits more than the command line (`fast-math`,
//!   `Ofast`, `no-math-errno`, `no-trapping-math`, `no-wrapv` under `-fwrapv`)
//!   is accepted and ignored, with a warning: compiling the function without
//!   the permission is one of the executions it allows;
//! - an option that asks for more than the command line gives (`wrapv`,
//!   `trapv`, `math-errno` under `-fno-math-errno`, `rounding-math`,
//!   `no-builtin`, `no-delete-null-pointer-checks`, any `-m` option) is refused
//!   by name, since the function may rely on it.
//!
//! GCC reads a list's options in order, an option that starts with `-` as
//! written, one that starts with `O` as `-O...`, a number as `-O` of it,
//! and any other as `-f...` (`parse_optimize_options` in
//! `c-family/c-common.cc`); the last level wins.
//! GNU extension: GCC manual, "Common Function Attributes", `optimize`, and
//! "Function Specific Option Pragmas".

use super::{
    CompilerConfiguration,
    FloatingPointGroup,
    FpContract,
    RelaxedFloatingPoint,
};

/// An optimization level, as the macros GCC defines for it read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OptimizeLevel {
    /// `__OPTIMIZE__`.
    pub(crate) optimize: bool,
    /// `__OPTIMIZE_SIZE__`.
    pub(crate) size:     bool,
}

/// What bcc makes of one `optimize` list, or of several in order.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OptimizeList<'a> {
    /// The level the list leaves: its last, if it names one.
    pub(crate) level:   Option<OptimizeLevel>,
    /// The options the list leaves in force, as GCC would compile the
    /// function, which GCC's floating-point macros report after a pragma.
    pub(crate) options: CompilerConfiguration,
    /// An option that asks for more than the command line gives, which bcc
    /// refuses by name.
    pub(crate) refused: Option<&'a str>,
    /// An option that permits more than the command line, which bcc
    /// accepts and ignores.
    pub(crate) ignored: Option<&'a str>,
}

/// The option [`read_optimize_list`] names where an aspect differed from
/// the command line's before the lists it reads.
const INHERITED: &str = "";

/// Reads the `optimize` lists `texts` in order over `before`, the options
/// in force before them (the command line's for an attribute, the previous
/// pragmas' for a pragma), and compares what they leave with
/// `command_line`, the options every function is compiled with.
pub(crate) fn read_optimize_list<'a>(
    texts: impl IntoIterator<Item = &'a str>,
    before: CompilerConfiguration,
    command_line: CompilerConfiguration,
) -> OptimizeList<'a> {
    let mut list = OptimizeList {
        level:   None,
        options: before,
        refused: None,
        ignored: None,
    };
    // Which option first made each aspect stricter or looser than the
    // command line, if it still is; `INHERITED` where it already was before
    // these lists, which they do not answer for.
    let mut stricter_by: [Option<&str>; ASPECTS] = [None; ASPECTS];
    let mut looser_by: [Option<&str>; ASPECTS] = [None; ASPECTS];
    let (stricter, looser) = (
        stricter_aspects(before, command_line),
        stricter_aspects(command_line, before),
    );
    for aspect in 0..ASPECTS {
        if stricter & (1 << aspect) != 0 {
            stricter_by[aspect] = Some(INHERITED);
        }
        if looser & (1 << aspect) != 0 {
            looser_by[aspect] = Some(INHERITED);
        }
    }
    for option in texts.into_iter().flat_map(|text| text.split(',')) {
        match optimize_option(option) {
            | OptimizeOption::Level(level) => list.level = Some(level),
            | OptimizeOption::Performance | OptimizeOption::Met => {},
            | OptimizeOption::Refused => {
                list.refused = list.refused.or(Some(option.trim()));
            },
            | OptimizeOption::Permission => {
                list.ignored = Some(option.trim());
            },
            | OptimizeOption::Fast => {
                list.level = Some(OptimizeLevel {
                    optimize: true,
                    size:     false,
                });
                list.options = FloatingPointGroup::Fast.apply(list.options, true);
            },
            | OptimizeOption::Configured(change) => list.options = change.apply(list.options),
        }
        let (stricter, looser) = (
            stricter_aspects(list.options, command_line),
            stricter_aspects(command_line, list.options),
        );
        for aspect in 0..ASPECTS {
            if stricter & (1 << aspect) != 0 && stricter_by[aspect].is_none() {
                stricter_by[aspect] = Some(option.trim());
            } else if stricter & (1 << aspect) == 0 {
                stricter_by[aspect] = None;
            }
            if looser & (1 << aspect) != 0 && looser_by[aspect].is_none() {
                looser_by[aspect] = Some(option.trim());
            } else if looser & (1 << aspect) == 0 {
                looser_by[aspect] = None;
            }
        }
    }
    let own =
        |by: [Option<&'a str>; ASPECTS]| by.into_iter().flatten().find(|option| !option.is_empty());
    list.refused = list.refused.or(own(stricter_by));
    list.ignored = own(looser_by).or(list.ignored);
    list
}

/// An option of GCC's `optimize` lists, as bcc reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptimizeOption {
    /// `-O`, `-O0` to `-O3`, `-Os`, `-Oz` or `-Og`, or a number: whether it
    /// optimizes, and whether for size, as `__OPTIMIZE__` and
    /// `__OPTIMIZE_SIZE__` say.
    Level(OptimizeLevel),
    /// `-Ofast`: `-O3` with `-ffast-math`.
    Fast,
    /// An option that changes only how fast or small the code is.
    Performance,
    /// An option whose contract bcc's output meets as it is: it makes no
    /// type-based aliasing assumption (`no-strict-aliasing`), evaluates each
    /// floating type in its own format (`float-store`), never introduces
    /// data races, and never needs an interposable call.
    Met,
    /// An option that only gives up a guarantee bcc does not exploit, so
    /// compiling without it is one of the executions it permits:
    /// `allow-store-data-races`, `no-semantic-interposition`.
    Permission,
    /// An option bcc models, whose effect [`stricter_aspects`] compares with
    /// the command line's.
    Configured(Change),
    /// An option a function may rely on that bcc does not model per
    /// function: `no-builtin`, `no-delete-null-pointer-checks`,
    /// `single-precision-constant`, `wrapv-pointer`, `no-strict-overflow`,
    /// `semantic-interposition`, and any option that is no `-f` option.
    Refused,
}

/// A modeled option's change to the options in force, as the command line
/// makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// `fast-math`, `unsafe-math-optimizations`, `finite-math-only` or
    /// their `no-` forms.
    Group(FloatingPointGroup, bool),
    /// `no-signed-zeros` and its kin, relaxed (true) or kept.
    Relaxed(RelaxedFloatingPoint, bool),
    SignalingNans(bool),
    RoundingMath(bool),
    /// `excess-precision=standard` (true) or `=fast`.
    StandardExcessPrecision(bool),
    Contraction(FpContract),
    Wrapv(bool),
    Trapv(bool),
    Exceptions(bool),
    NonCallExceptions(bool),
}

impl Change {
    fn apply(self, options: CompilerConfiguration) -> CompilerConfiguration {
        match self {
            | Self::Group(group, relaxed) => group.apply(options, relaxed),
            | Self::Relaxed(option, relaxed) =>
                options.with_relaxed_floating_point(option, relaxed),
            | Self::SignalingNans(enabled) => options.with_signaling_nans(enabled),
            | Self::RoundingMath(enabled) => options.with_rounding_math(enabled),
            | Self::StandardExcessPrecision(standard) =>
                options.with_standard_excess_precision(standard),
            | Self::Contraction(contraction) => options.with_contraction(Some(contraction)),
            | Self::Wrapv(enabled) => options.with_wrapv(enabled),
            | Self::Trapv(enabled) => options.with_trapv(enabled),
            | Self::Exceptions(enabled) => options.with_exceptions(enabled),
            | Self::NonCallExceptions(enabled) => options.with_non_call_exceptions(enabled),
        }
    }
}

/// The aspects [`stricter_aspects`] compares: each relaxed floating-point
/// guarantee, then signaling NaNs, rounding math, contraction, `-fwrapv`,
/// `-ftrapv`, exceptions and non-call exceptions.
const ASPECTS: usize = 16 + 7;

/// The aspects in which `options` asks for more than `than` gives: a
/// floating-point guarantee `than` gives up and `options` keeps, signaling
/// NaNs or rounding math `options` asks for and `than` does not, no
/// contraction where `than` contracts, and wrapping, trapping or exceptions
/// `than` lacks. Each bit is an index below [`ASPECTS`].
fn stricter_aspects(options: CompilerConfiguration, than: CompilerConfiguration) -> u32 {
    let mut aspects = 0;
    for bit in 0..16u32 {
        let mask = 1u16 << bit;
        if than.relaxed_floating_point_bits() & mask != 0
            && options.relaxed_floating_point_bits() & mask == 0
        {
            aspects |= 1 << bit;
        }
    }
    let flags = [
        (options.signaling_nans(), than.signaling_nans()),
        (options.rounding_math(), than.rounding_math()),
        (
            !options.fast_math_flags().contract,
            !than.fast_math_flags().contract,
        ),
        (options.wrapv(), than.wrapv()),
        (options.trapv(), than.trapv()),
        (options.exceptions(), than.exceptions()),
        (options.non_call_exceptions(), than.non_call_exceptions()),
    ];
    for (index, (asks, gives)) in flags.into_iter().enumerate() {
        if asks && !gives {
            aspects |= 1 << (16 + index);
        }
    }
    aspects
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
            | "fast" => OptimizeOption::Fast,
            | _ if rest.bytes().all(|byte| byte.is_ascii_digit()) => level(true, false),
            | _ => OptimizeOption::Refused,
        };
    }
    let name = if text.starts_with('-') {
        match option.strip_prefix('f') {
            | Some(name) => name,
            // `-m`, `-W` and the rest are no optimization options.
            | None => return OptimizeOption::Refused,
        }
    } else {
        option
    };
    let (positive, name) = match name.strip_prefix("no-") {
        | Some(name) => (false, name),
        | None => (true, name),
    };
    let (name, value) = match name.split_once('=') {
        | Some((name, value)) => (name, Some(value)),
        | None => (name, None),
    };
    flag_option(name, positive, value)
}

/// What the `-f` option `name` (`positive` without `no-`, with `value`
/// after `=`) is in an `optimize` list.
fn flag_option(name: &str, positive: bool, value: Option<&str>) -> OptimizeOption {
    use OptimizeOption::{
        Configured,
        Met,
        Permission,
        Refused,
    };
    use RelaxedFloatingPoint as Relaxed;
    let relaxed = |option, relaxing_spelling: bool| {
        Configured(Change::Relaxed(option, positive == relaxing_spelling))
    };
    match name {
        | "fast-math" => Configured(Change::Group(FloatingPointGroup::Fast, positive)),
        | "unsafe-math-optimizations" =>
            Configured(Change::Group(FloatingPointGroup::Unsafe, positive)),
        | "finite-math-only" => Configured(Change::Group(FloatingPointGroup::Finite, positive)),
        | "signed-zeros" => relaxed(Relaxed::NoSignedZeros, false),
        | "reciprocal-math" => relaxed(Relaxed::ReciprocalMath, true),
        | "trapping-math" => relaxed(Relaxed::NoTrappingMath, false),
        | "math-errno" => relaxed(Relaxed::NoMathErrno, false),
        | "associative-math" => relaxed(Relaxed::AssociativeMath, true),
        | "cx-limited-range" => relaxed(Relaxed::CxLimitedRange, true),
        | "cx-fortran-rules" => relaxed(Relaxed::CxFortranRules, true),
        | "signaling-nans" => Configured(Change::SignalingNans(positive)),
        | "rounding-math" => Configured(Change::RoundingMath(positive)),
        | "excess-precision" => match value {
            | Some("standard") => Configured(Change::StandardExcessPrecision(true)),
            | Some("fast") => Configured(Change::StandardExcessPrecision(false)),
            // GCC's `16` changes how `_Float16` is evaluated.
            | _ => Refused,
        },
        | "fp-contract" => match value {
            | Some("off") => Configured(Change::Contraction(FpContract::Off)),
            | Some("on") => Configured(Change::Contraction(FpContract::On)),
            | Some("fast") => Configured(Change::Contraction(FpContract::Fast)),
            | _ => Refused,
        },
        | "wrapv" => Configured(Change::Wrapv(positive)),
        | "trapv" => Configured(Change::Trapv(positive)),
        | "exceptions" => Configured(Change::Exceptions(positive)),
        | "non-call-exceptions" => Configured(Change::NonCallExceptions(positive)),
        // `-fno-strict-overflow` is `-fwrapv -fwrapv-pointer`. A library
        // function may be user code under `no-builtin`, and a null pointer
        // an address under `no-delete-null-pointer-checks`.
        | "strict-overflow" | "builtin" | "delete-null-pointer-checks" if !positive => Refused,
        | _ if name.starts_with("builtin-") && !positive => Refused,
        // bcc models none of these per function: the positive forms ask
        // for pointer wrapping, interposable calls and single-precision
        // constants, the negative forms for nothing bcc does not give.
        | "wrapv-pointer" | "semantic-interposition" | "single-precision-constant" if positive =>
            Refused,
        | "semantic-interposition" => Permission,
        | "allow-store-data-races" if positive => Permission,
        | "strict-overflow"
        | "builtin"
        | "delete-null-pointer-checks"
        | "wrapv-pointer"
        | "single-precision-constant"
        | "strict-aliasing"
        | "float-store"
        | "protect-parens"
        | "permitted-flt-eval-methods"
        | "allow-store-data-races"
        | "isolate-erroneous-paths-attribute"
        | "isolate-erroneous-paths-dereference" => Met,
        | _ => OptimizeOption::Performance,
    }
}

#[cfg(test)]
mod tests;
