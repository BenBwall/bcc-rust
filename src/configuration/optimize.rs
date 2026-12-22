//! What GCC's `optimize` attribute and `#pragma GCC optimize` ask of a
//! function, and what bcc does with it. GCC applies only the options it
//! marks as optimization options to the function, and ignores any other
//! with "bad option" (`parse_optimize_options` in `c-family/c-common.cc`),
//! which bcc follows from GCC 14's list (`optimize/gcc-optimize-options.list`,
//! [`gcc_ignored_option`]). bcc has no per-function options otherwise:
//! every function is compiled with the command line's. So each list is
//! applied to the options in force before it as GCC applies it
//! ([`read_optimize_list`]), and the result is compared with the command
//! line's. Of the options GCC applies:
//!
//! - an optimization level, or an option that changes only how fast or small
//!   the code is, is honored as far as anything can tell;
//! - an option bcc's output already meets (`no-strict-aliasing`: bcc makes no
//!   type-based aliasing assumption), or that asks for what the command line
//!   gives (`short-enums` under `-fshort-enums`), is honored as it is;
//! - an option that only permits more than the command line (`fast-math`,
//!   `Ofast`, `no-math-errno`, `no-trapping-math`, `no-wrapv` under `-fwrapv`)
//!   is accepted and ignored, with a warning: compiling the function without
//!   the permission is one of the executions it allows;
//! - an option that asks for protection bcc gives per function
//!   (`stack-protector-all` under a command-line stack protector,
//!   `no-stack-protector`, `align-functions=32`) is honored through the
//!   function's attributes ([`FunctionRequest`]);
//! - any other option whose effect a program can observe, in its results, its
//!   layout, its ABI or the contents its object must have (`wrapv`,
//!   `rounding-math`, `math-errno` under `-fno-math-errno`, `pack-struct`,
//!   `short-enums`, `strict-volatile-bitfields`, `patchable-function-entry=`),
//!   is refused by name, since the function may rely on it.
//!
//! GCC reads a list's options in order, an option that starts with `-` as
//! written, one that starts with `O` as `-O...`, a number as `-O` of it,
//! and any other as `-f...`; it applies them after the command line's
//! optimization options, and a level, the list's last or the command
//! line's, first resets `-ffast-math` to what the level implies
//! (`decode_options` and `default_options_optimization` in `opts.cc`).
//! GNU extension: GCC manual, "Common Function Attributes", `optimize`, and
//! "Function Specific Option Pragmas".

use super::{
    CompilerConfiguration,
    FloatingPointGroup,
    FpContract,
    RelaxedFloatingPoint,
};
use crate::target::{
    StackProtector,
    Target,
};

/// An optimization level, as the macros GCC defines for it read it, and
/// whether it is `-Ofast`, which implies `-ffast-math`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OptimizeLevel {
    /// `__OPTIMIZE__`.
    pub(crate) optimize: bool,
    /// `__OPTIMIZE_SIZE__`.
    pub(crate) size:     bool,
    /// `-Ofast`.
    pub(crate) fast:     bool,
}

/// The options GCC has in force at a point of a unit
/// (`optimization_current_node`), which its floating-point macros report
/// after a pragma.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GccOptions {
    pub(crate) level:   OptimizeLevel,
    pub(crate) options: CompilerConfiguration,
}

impl GccOptions {
    /// The command line's options, which GCC puts back in force after each
    /// function definition (`optimization_default_node`).
    pub(crate) const fn command_line(configuration: CompilerConfiguration) -> Self {
        let (optimize, size) = configuration.optimization();
        Self {
            level:   OptimizeLevel {
                optimize,
                size,
                fast: false,
            },
            options: configuration,
        }
    }
}

/// What a function's `optimize` lists ask of its code that bcc gives per
/// function, through the attributes it has for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FunctionRequest {
    /// The last `stack-protector*` option (true) or `no-stack-protector`
    /// (false): a guard, as GNU `stack_protect` gives under a command-line
    /// stack protector, or none, as `no_stack_protector`.
    pub(crate) stack_protector: Option<bool>,
    /// The alignment `align-functions=` or `min-function-alignment=` asks
    /// for the function's code, as GNU `aligned` gives it; 0 for none.
    pub(crate) alignment:       u32,
}

/// What bcc makes of one `optimize` list, or of several in order.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OptimizeList<'a> {
    /// The options GCC has in force after the lists, as it would compile
    /// the function.
    pub(crate) gcc:     GccOptions,
    /// An option a function may rely on that asks for what bcc does not
    /// give it, which bcc refuses by name, as written.
    pub(crate) refused: Option<&'a str>,
    /// An option that permits more than the command line, which bcc
    /// accepts and ignores, as written.
    pub(crate) ignored: Option<&'a str>,
    /// What the lists ask that bcc gives per function.
    pub(crate) request: FunctionRequest,
}

/// The option [`read_optimize_list`] names where an aspect differed from
/// the command line's before the lists it reads.
const INHERITED: &str = "";

/// GCC 14's per-function options, `name` or `name=` for one with a value,
/// with the languages of an option for another language.
const GCC_OPTIONS: &str = include_str!("optimize/gcc-optimize-options.list");

/// How GCC ignores an option of an `optimize` list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GccIgnored {
    /// No optimization option: "bad option '...' to attribute 'optimize'",
    /// in `-Wattributes` (or "to pragma", in `-Wpragmas`).
    Bad,
    /// An option for these other languages, which GCC takes with
    /// "command-line option '...' is valid for ... but not for C".
    OtherLanguage(&'static str),
}

/// How GCC ignores `option`, one option of an `optimize` list, if it does,
/// with the option as GCC writes it, in two parts: `-f` before a name
/// written without a dash.
pub(crate) fn gcc_ignored_option(option: &str) -> Option<(GccIgnored, (&'static str, &str))> {
    let text = option.trim();
    if text.is_empty()
        || text
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let (prefix, name) = match text.strip_prefix('-') {
        | Some(rest) if rest.starts_with('O') => return None,
        | Some(rest) => match rest.strip_prefix('f') {
            | Some(name) => ("-f", name),
            | None => return Some((GccIgnored::Bad, ("", text))),
        },
        | None if text.starts_with('O') => return None,
        | None => ("-f", text),
    };
    let key = match name.split_once('=') {
        | Some((name, _)) => (name, true),
        | None => (name, false),
    };
    let entry = GCC_OPTIONS.lines().find(|line| {
        let listed = line.split(' ').next().unwrap_or_default();
        !line.starts_with('#')
            && match listed.strip_suffix('=') {
                | Some(listed) => key == (listed, true),
                | None => key == (listed, false),
            }
    });
    let spelled = (prefix, name);
    match entry {
        | None => Some((GccIgnored::Bad, spelled)),
        | Some(line) => line.split_once(' ').map(|(_, languages)| {
            let languages = if languages == "C++/D/ObjC++" {
                "C++/D/ObjC++"
            } else {
                "C++/ObjC++"
            };
            (GccIgnored::OtherLanguage(languages), spelled)
        }),
    }
}

/// Reads the `optimize` lists `texts` in order as GCC applies them over
/// `base`, the options GCC has in force before them, and compares what they
/// leave with `command_line`, the options every function is compiled with.
pub(crate) fn read_optimize_list<'a>(
    texts: &[&'a str],
    base: GccOptions,
    command_line: CompilerConfiguration,
) -> OptimizeList<'a> {
    let options_of = || texts.iter().flat_map(|text| text.split(','));
    // The level: the base's, the command line's if it gave one (it
    // optimizes), then the list's last.
    let mut level = base.level;
    if command_line.optimization().0 {
        level = GccOptions::command_line(command_line).level;
    }
    // The list's last `-Ofast`, if it decides the level.
    let mut fast = None;
    for option in options_of() {
        match optimize_option(option, command_line) {
            | OptimizeOption::Level(written) => (level, fast) = (written, None),
            | OptimizeOption::Fast => (level, fast) = (FAST, Some(option.trim())),
            | _ => {},
        }
    }
    // The level resets `-ffast-math`; the command line's own floating
    // options come back after it.
    let reset = |fast| {
        with_floating_aspects(
            FloatingPointGroup::Fast.apply(base.options, fast),
            command_line.explicit_floating(),
            floating_aspects(command_line),
        )
    };
    let options = reset(level.fast);
    // What a reset without `-Ofast` leaves is no option's of these lists;
    // what `-Ofast` gives up is its own.
    let inherited = reset(false);
    let mut list = OptimizeList {
        gcc:     GccOptions { level, options },
        refused: None,
        ignored: None,
        request: FunctionRequest::default(),
    };
    // Which option first made each aspect stricter or looser than the
    // command line, if it still is; `INHERITED` where it already was before
    // these lists, which they do not answer for.
    let mut stricter_by: [Option<&str>; ASPECTS] = [None; ASPECTS];
    let mut looser_by: [Option<&str>; ASPECTS] = [None; ASPECTS];
    let (stricter, looser) = (
        stricter_aspects(inherited, command_line),
        stricter_aspects(command_line, inherited),
    );
    let (fast_stricter, fast_looser) = (
        stricter_aspects(options, command_line),
        stricter_aspects(command_line, options),
    );
    for aspect in 0..ASPECTS {
        let bit = 1 << aspect;
        if stricter & bit != 0 {
            stricter_by[aspect] = Some(INHERITED);
        } else if fast_stricter & bit != 0 {
            stricter_by[aspect] = fast;
        }
        if looser & bit != 0 {
            looser_by[aspect] = Some(INHERITED);
        } else if fast_looser & bit != 0 {
            looser_by[aspect] = fast;
        }
    }
    for option in options_of() {
        list.read(option, command_line);
        let (stricter, looser) = (
            stricter_aspects(list.gcc.options, command_line),
            stricter_aspects(command_line, list.gcc.options),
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

/// `-Ofast`.
const FAST: OptimizeLevel = OptimizeLevel {
    optimize: true,
    size:     false,
    fast:     true,
};

impl<'a> OptimizeList<'a> {
    /// Reads `option`, one option of a list, after the ones before it.
    fn read(&mut self, option: &'a str, command_line: CompilerConfiguration) {
        let written = option.trim();
        match optimize_option(option, command_line) {
            | OptimizeOption::Level(_)
            | OptimizeOption::Fast
            | OptimizeOption::Performance
            | OptimizeOption::Met
            | OptimizeOption::GccIgnores => {},
            | OptimizeOption::Refused => self.refused = self.refused.or(Some(written)),
            | OptimizeOption::Permission => self.ignored = Some(written),
            | OptimizeOption::Configured(change) =>
                self.gcc.options = change.apply(self.gcc.options),
            | OptimizeOption::StackProtector(guard) => {
                // A guard bcc gives only where the command line protects
                // some functions; going without one asks for nothing.
                let protector = command_line.code_options().hardening.stack_protector;
                let linux = matches!(command_line.target(), Target::LinuxGnu | Target::LinuxMusl);
                if guard && (protector == StackProtector::Off || !linux) {
                    self.refused = self.refused.or(Some(written));
                }
                self.request.stack_protector = Some(guard);
            },
            | OptimizeOption::Alignment(alignment) =>
                self.request.alignment = self.request.alignment.max(alignment),
        }
    }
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
    /// An option whose contract bcc's output meets as it is, or that asks
    /// for what the command line already gives: it makes no type-based
    /// aliasing assumption (`no-strict-aliasing`), evaluates each floating
    /// type in its own format (`float-store`), never introduces data races,
    /// and never needs an interposable call.
    Met,
    /// An option that only gives up a guarantee bcc does not exploit, so
    /// compiling without it is one of the executions it permits:
    /// `allow-store-data-races`, `no-semantic-interposition`,
    /// `omit-frame-pointer`.
    Permission,
    /// An option bcc models, whose effect [`stricter_aspects`] compares with
    /// the command line's.
    Configured(Change),
    /// `stack-protector`, `-strong` or `-all` (true), or
    /// `no-stack-protector`.
    StackProtector(bool),
    /// `align-functions=N` or `min-function-alignment=N`: the alignment.
    Alignment(u32),
    /// An option GCC ignores ([`gcc_ignored_option`]).
    GccIgnores,
    /// An option a function may rely on, or whose effect a program can
    /// observe, that bcc does not give it: `no-delete-null-pointer-checks`,
    /// `single-precision-constant`, `wrapv-pointer`,
    /// `semantic-interposition`, a layout or ABI option that differs from
    /// the command line's, `patchable-function-entry=`, a hardening option,
    /// and an invalid level, which GCC rejects.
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

/// The floating-point aspects GCC's `-ffast-math` and a level's reset of it
/// touch: each relaxed guarantee, then signaling NaNs and rounding math.
const FLOATING: u32 = (1 << 18) - 1;

/// The floating-point aspects of `options` in force, one bit each, as
/// [`FLOATING`] orders them.
fn floating_aspects(options: CompilerConfiguration) -> u32 {
    u32::from(options.relaxed_floating_point_bits())
        | u32::from(options.signaling_nans()) << 16
        | u32::from(options.rounding_math()) << 17
}

/// `options` with the floating-point aspects in `mask` set as `values`
/// has them.
fn with_floating_aspects(
    mut options: CompilerConfiguration,
    mask: u32,
    values: u32,
) -> CompilerConfiguration {
    for option in RelaxedFloatingPoint::ALL {
        let bit = u32::from(option.bit());
        if mask & bit != 0 {
            options = options.with_implied_floating_point(option, values & bit != 0);
        }
    }
    if mask & (1 << 16) != 0 {
        options = options.with_signaling_nans(values & (1 << 16) != 0);
    }
    if mask & (1 << 17) != 0 {
        options = options.with_rounding_math(values & (1 << 17) != 0);
    }
    options
}

/// The floating-point aspects `apply`, one command-line option, sets
/// whatever they were before it, over `options`: those it leaves the same
/// from every aspect given up and from every one kept.
pub(crate) fn floating_options_set(
    apply: impl Fn(CompilerConfiguration) -> CompilerConfiguration,
    options: CompilerConfiguration,
) -> u32 {
    let kept = apply(with_floating_aspects(options, FLOATING, 0));
    let given_up = apply(with_floating_aspects(options, FLOATING, FLOATING));
    !(floating_aspects(kept) ^ floating_aspects(given_up)) & FLOATING
}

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

/// What GCC reads `text`, one option of an `optimize` list, as, under
/// `command_line`.
fn optimize_option(text: &str, command_line: CompilerConfiguration) -> OptimizeOption {
    let text = text.trim();
    let level = |optimize, size| {
        OptimizeOption::Level(OptimizeLevel {
            optimize,
            size,
            fast: false,
        })
    };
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
            // GCC rejects the list.
            | _ => OptimizeOption::Refused,
        };
    }
    if gcc_ignored_option(text).is_some() {
        return OptimizeOption::GccIgnores;
    }
    let name = if text.starts_with('-') {
        option.strip_prefix('f').unwrap_or(option)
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
    flag_option(name, positive, value, command_line)
}

/// What the `-f` option `name` (`positive` without `no-`, with `value`
/// after `=`), one GCC applies per function, is in an `optimize` list
/// under `command_line`. One that changes only speed or size, the last
/// arm, is a performance option.
fn flag_option(
    name: &str,
    positive: bool,
    value: Option<&str>,
    command_line: CompilerConfiguration,
) -> OptimizeOption {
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
    // A layout or code option: met where the command line has it as the
    // list asks, refused where it differs.
    let same = |given: bool| if given { Met } else { Refused };
    let code = command_line.code_options();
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
        // bcc initializes no automatic object it is not asked to.
        | "trivial-auto-var-init" => match value {
            | Some("uninitialized") => Met,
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
        // Layout and ABI: a structure's members, an enumeration's or
        // `wchar_t`'s size, how a structure is returned.
        | "pack-struct" => match value {
            | None => same(command_line.pack_structures() == positive),
            | Some(value) => same(
                value.parse::<u32>().ok() == Some(command_line.default_pack())
                    && !command_line.pack_structures(),
            ),
        },
        | "short-enums" => same(command_line.layout().short_enums == positive),
        | "short-wchar" => same(command_line.short_wchar() == positive),
        | "reg-struct-return" => Refused,
        // The width of a volatile bit-field's accesses.
        | "strict-volatile-bitfields" => same(code.strict_volatile_bit_fields == positive),
        // Protection bcc gives per function, or the command line gives.
        // GCC guards only `stack_protect` functions under `-explicit`, which
        // bcc gives per function only where the command line says so.
        | "stack-protector-explicit" if positive =>
            same(code.hardening.stack_protector == StackProtector::Explicit),
        | "stack-protector" | "stack-protector-strong" | "stack-protector-all" =>
            OptimizeOption::StackProtector(positive),
        | "align-functions" | "min-function-alignment" => match value
            .and_then(|value| value.split(':').next())
            .and_then(|value| value.parse::<u32>().ok())
        {
            | Some(alignment) if positive && alignment > 1 =>
                OptimizeOption::Alignment(alignment.next_power_of_two()),
            | _ => Met,
        },
        | "omit-frame-pointer" if !positive => same(code.hardening.keep_frame_pointer),
        | "stack-clash-protection" => same(code.hardening.stack_clash == positive),
        | "stack-check" => match value {
            | Some("no") => Met,
            | _ if !positive => Met,
            | _ => Refused,
        },
        | "patchable-function-entry" => match value {
            | Some("0") | None => Met,
            | Some(_) => Refused,
        },
        | "harden-compares" | "harden-conditional-branches" | "harden-control-flow-redundancy" =>
            if positive {
                Refused
            } else {
                Met
            },
        | "unwind-tables" | "asynchronous-unwind-tables" =>
            if positive {
                same(!code.omit_unwind_tables)
            } else {
                Met
            },
        // A null pointer is an address under
        // `no-delete-null-pointer-checks`.
        | "delete-null-pointer-checks" if !positive => Refused,
        // bcc models none of these per function: the positive forms ask
        // for pointer wrapping, interposable calls and single-precision
        // constants, the negative forms for nothing bcc does not give.
        | "wrapv-pointer" | "semantic-interposition" | "single-precision-constant" if positive =>
            Refused,
        | "semantic-interposition" | "omit-frame-pointer" => Permission,
        | "allow-store-data-races" if positive => Permission,
        | "delete-null-pointer-checks"
        | "wrapv-pointer"
        | "single-precision-constant"
        | "strict-aliasing"
        | "ipa-strict-aliasing"
        | "float-store"
        | "allow-store-data-races"
        | "isolate-erroneous-paths-attribute"
        | "isolate-erroneous-paths-dereference"
        | "unreachable-traps"
        | "fp-int-builtin-inexact"
        | "hardcfr-check-exceptions"
        | "hardcfr-check-noreturn-calls"
        | "hardcfr-check-returning-calls"
        | "hardcfr-skip-leaf"
        | "toplevel-reorder"
        | "plt"
        | "section-anchors"
        | "live-patching"
        | "keep-gc-roots-live"
        | "unconstrained-commons"
        | "finite-loops"
        | "stack-reuse"
        | "lifetime-dse" => Met,
        | _ => OptimizeOption::Performance,
    }
}

#[cfg(test)]
mod tests;
