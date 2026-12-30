//! The x86-64 features beyond the baseline that `-mavx2` and its kin ask for,
//! that `-march=` names in groups, and that a function's `target` attribute
//! changes for its own code. Each option turns on what its feature needs and
//! off what needs it, as GCC and Clang do, and the result decides the
//! predefined macros, what LLVM may generate, and, for AVX, how vectors of 32
//! bytes and more travel. The intrinsics of bcc's headers from SSE3 on ask the
//! calling function for their features, through their functions' `target`
//! attributes and their builtins, as GCC's and Clang's do.
//!
//! Some features a function may use without having them ([`LENDABLE`]): those
//! up to SSE4.2 of a processor `-march=` names that bcc ignores, which GCC and
//! Clang would turn on, and under `cl` and TCC, which take their intrinsics
//! anywhere, all of them. A function that calls such an intrinsic or builtin
//! borrows the feature for its own code ([`LentFeatures`]); the command line's
//! code and macros stay without it.
//!
//! The last `-march=` names defaults, which an explicit option outranks
//! wherever it stands: `-mno-avx -march=x86-64-v3` has no AVX, and `-mavx2
//! -march=x86-64` keeps AVX2. POPCNT and CRC32 come with SSE4.2 only by
//! default: neither is needed by it, so `-mavx -mno-popcnt` keeps AVX. XSAVE is
//! where the compilers part: AVX needs it in GCC, so `-mno-xsave` turns AVX
//! off, while in Clang it comes with AVX only by default, as POPCNT does, so
//! `-mno-xsave` leaves AVX on and turning AVX off takes XSAVE with it. These
//! are `i386-options.cc`'s `ix86_option_override_internal` in GCC and
//! `TargetInfo::initFeatureMap` in Clang (`clang/lib/Basic/Targets/X86.cpp`).
//! The command line implements 45 of the features ([`COMMAND_LINE`]): those
//! whose intrinsics bcc's headers give, AVX-512's among them
//! (`docs/design/avx512.md`); the others are options bcc only warns about.
//! It turns any feature off, though, with the `-mno-` option the identity's
//! compiler takes ([`is_feature_option`]), so that `-march=diamondrapids
//! -mno-apxf` leaves LLVM without APX, as in Clang.
//!
//! A `target` attribute (`"avx2,no-bmi,arch=haswell,tune=znver3"`) reads
//! like those options, from the command line's features, over every feature
//! and processor either compiler knows: `table.rs` holds what each compiler
//! accepts and turns on, measured by `scripts/measure_x86_target_attribute.py`.
//! Each compiler reads the text its own way ([`target_attribute_faults`]):
//! Clang trims each part and ignores the whole attribute, with a warning,
//! for one it does not know; GCC takes the parts as written and refuses one
//! it does not know. In Clang `arch=` replaces the processor's defaults; in
//! GCC it also forgets every feature turned on or off before it, the command
//! line's too.
//! GCC manual, "x86 Options" and "x86 Function Attributes"; Clang Command Line
//! Reference, "X86"; Clang Attributes Reference, "target".

mod gcc_builtins;
mod processors;
mod table;

use std::{
    ffi::CStr,
    fmt,
};

pub(crate) use processors::{
    MSVC_ARCH_VALID,
    WASM_CPUS,
    WASM_VALID,
};
use table::{
    ADX,
    AES,
    AVX,
    AVX2,
    AVX512BITALG,
    AVX512BW,
    AVX512CD,
    AVX512DQ,
    AVX512F,
    AVX512IFMA,
    AVX512VBMI,
    AVX512VBMI2,
    AVX512VL,
    AVX512VNNI,
    AVX512VPOPCNTDQ,
    AVXVNNI,
    BMI,
    BMI2,
    BUILTINS,
    CLFLUSHOPT,
    CLWB,
    CRC32,
    CX16,
    EVEX512,
    F16C,
    FEATURES,
    FMA,
    FMA4,
    FSGSBASE,
    GFNI,
    LZCNT,
    MOVBE,
    PCLMUL,
    POPCNT,
    PROCESSORS,
    RDPID,
    RDRND,
    RDSEED,
    SAHF,
    SHA,
    SSE3,
    SSE4_1,
    SSE4_2,
    SSSE3,
    VAES,
    VPCLMULQDQ,
    XSAVE,
    XSAVEC,
    XSAVEOPT,
    XSAVES,
};

/// One feature: its name in an option or attribute, LLVM's name, its macro,
/// whether GCC and Clang know it, and, for GCC and then Clang, the features
/// it needs, which it turns on and which turning off takes it along, and those
/// it turns on unless an option decided them.
struct Feature {
    name:       &'static str,
    llvm:       Option<&'static str>,
    macro_name: &'static str,
    gcc:        bool,
    clang:      bool,
    needs:      [u128; 2],
    defaults:   [u128; 2],
}

/// A processor `arch=` or `tune=` names: LLVM's names for it, whether each of
/// GCC and Clang takes it after `arch=` and after `tune=`, and its features
/// in each.
struct Processor {
    name:      &'static str,
    llvm:      Option<&'static str>,
    llvm_tune: Option<&'static str>,
    arch:      [bool; 2],
    tune:      [bool; 2],
    features:  [u128; 2],
}

/// The features `-m` options implement, in the order bcc defines their
/// macros and writes LLVM's feature string. GCC's EVEX512, which its AVX-512
/// features bring by default, only adds `__EVEX512__`: bcc refuses
/// `-mno-evex512`, having no AVX-512 without 512-bit vectors.
const COMMAND_LINE: [u128; 45] = [
    SSE3,
    SSSE3,
    SSE4_1,
    SSE4_2,
    POPCNT,
    CRC32,
    AVX,
    AVX2,
    FMA,
    F16C,
    BMI,
    BMI2,
    LZCNT,
    MOVBE,
    AES,
    PCLMUL,
    XSAVE,
    SAHF,
    RDRND,
    RDSEED,
    SHA,
    ADX,
    FSGSBASE,
    XSAVEOPT,
    XSAVEC,
    XSAVES,
    CLFLUSHOPT,
    CLWB,
    RDPID,
    AVX512F,
    AVX512VL,
    AVX512BW,
    AVX512DQ,
    AVX512CD,
    AVX512VBMI,
    AVX512VBMI2,
    AVX512VNNI,
    AVX512BITALG,
    AVX512VPOPCNTDQ,
    AVX512IFMA,
    VPCLMULQDQ,
    VAES,
    GFNI,
    AVXVNNI,
    EVEX512,
];

const COMMAND_LINE_MASK: u128 = {
    let mut mask = 0;
    let mut at = 0;
    while at < COMMAND_LINE.len() {
        mask |= COMMAND_LINE[at];
        at += 1;
    }
    mask
};

const ALL_FEATURES: u128 = u128::MAX >> (128 - FEATURES.len());

/// The features a command line's `-mno-` option turns off: every one, so
/// that no feature a processor brings stays on against the option, but
/// GCC's EVEX512, which bcc keeps with AVX-512. Which of the options the
/// identity's compiler takes is the drivers' and command line's check
/// (`known::takes_feature_option`).
const DISABLED: u128 = ALL_FEATURES & !EVEX512;

/// The features a function may borrow: those before AVX whose intrinsics
/// bcc's headers give, which change nothing about how vectors travel.
const LENDABLE: u128 = SSE3 | SSSE3 | SSE4_1 | SSE4_2 | POPCNT | CRC32;

const V2: u128 = SSE4_2 | SSE4_1 | SSSE3 | SSE3 | POPCNT | SAHF;
const V3: u128 = V2 | AVX | AVX2 | FMA | F16C | BMI | BMI2 | LZCNT | MOVBE | XSAVE;
/// x86-64-v4 adds AVX-512's foundation, its vector length, byte and word,
/// doubleword and quadword, and conflict detection extensions (and GCC's
/// EVEX512, which AVX512F brings by default). System V AMD64 psABI §1.1,
/// "x86-64 micro-architecture levels".
const V4: u128 = V3 | AVX512F | AVX512VL | AVX512BW | AVX512DQ | AVX512CD;

/// The features whose `no-` form makes GCC 14 build a `target`'s options
/// anew even where they come out as the command line's, measured with
/// `#pragma GCC target("rdrnd")` and then `("no-rdrnd,no-FEATURE")` over
/// every feature: the rest leave the earlier options in force, as a
/// `target` that changes nothing does
/// (`tests/fixtures/preprocessing/gcc-target-pragma.matrix`).
const REBUILDING: [&str; 11] = [
    "sse3", "ssse3", "sse4.1", "sse4.2", "avx", "avx2", "xsave", "mmx", "sse", "sse2", "fxsr",
];

/// The baseline's macros, each with the bit of its feature in
/// [`BASELINE`]'s order: GCC 14's `ix86_target_macros_internal`.
const BASELINE_MACROS: [(u8, &str); 6] = [
    (1, "__MMX__"),
    (2, "__FXSR__"),
    (3, "__SSE__"),
    (3, "__SSE_MATH__"),
    (4, "__SSE2__"),
    (4, "__SSE2_MATH__"),
];

/// The length of a buffer that holds LLVM's feature string for every feature
/// of [`COMMAND_LINE`] at once ([`X86Features::llvm_features`]).
pub(crate) const LLVM_FEATURES_BYTES: usize = 1024;

/// The features x86-64 always has. An attribute may name them; turning one
/// off is something bcc does not compile ([`FunctionTarget::refused`]).
const BASELINE: [&str; 5] = ["x87", "mmx", "fxsr", "sse", "sse2"];

/// The feature list bcc hands LLVM for the features `enabled` and those
/// explicitly `disabled`, on a processor name that brings `cpu_brings`: the
/// features to turn on and those to turn off. LLVM turns on with a feature
/// everything it implies (`vaes` brings `avx2`, `x86-64-v2` brings
/// `crc32`), which the identity's compiler may have off (GCC keeps VAES
/// after `-mno-avx2`), so the list is closed under LLVM's implications: a
/// feature on whose closure leaves `enabled` is turned off instead, as is
/// everything the processor name brings beyond what stays on. What LLVM
/// then has on is within `enabled`. The macros keep the identity's
/// compiler's features; bcc's intrinsics of a feature turned off this way
/// (VAES, VPCLMULQDQ) are written over the 128-bit instructions and need
/// none of what it implies.
fn llvm_list(enabled: u128, disabled: u128, cpu_brings: u128) -> (u128, u128) {
    let mut on = llvm_usable(enabled);
    // A function may borrow one feature up to SSE4.2 alone ([`LENDABLE`]),
    // SSE4.2 without SSE4.1 under `cl` or TCC: it gets what LLVM implies
    // with it, the lesser ones of the same family, rather than losing it.
    let mut lent = enabled & LENDABLE;
    while lent != 0 {
        let bit = lent.trailing_zeros() as usize;
        lent &= lent - 1;
        on |= processors::llvm::IMPLIES[bit];
    }
    // What a feature kept covers stays on in LLVM, whatever the options say:
    // turning it off would take the feature with it.
    let covered = covered_by(on);
    let off = (disabled | (enabled & !on) | (cpu_brings & !on)) & !covered;
    (on & !off, off)
}

/// The features whose instructions `features` include in an encoding of
/// their own, which LLVM implies with them and GCC does not: AVX-512
/// Foundation has EVEX forms of the FMA instructions and of the half-float
/// conversions (`VFMADD*`, `VCVTPH2PS`), which GCC 14 emits under `-mavx512f
/// -mno-fma` too. Intel SDM Vol. 1, §15.2 "Detection of AVX-512 Foundation
/// Instructions"; Vol. 2, `VFMADD132PD` and `VCVTPH2PS`, EVEX forms.
const fn covered_by(features: u128) -> u128 {
    if features & AVX512F != 0 {
        FMA | F16C
    } else {
        0
    }
}

/// Whether code with `enabled` converts between `_Float16` and `float` or
/// `double` by calling libgcc (`__extendhfsf2`, `__truncsfhf2`), as GCC 14
/// does without F16C where AVX-512 Foundation has only its 512-bit
/// conversions, no AVX512VL (`-march=knl -mno-f16c`, `-mavx512f`): LLVM
/// keeps F16C on under AVX512F ([`covered_by`]) and would use its VEX
/// `vcvtps2ph`. Intel SDM Vol. 2, `VCVTPS2PH`: the 128- and 256-bit EVEX
/// forms need AVX512VL.
const fn half_libcalls(enabled: u128) -> bool {
    enabled & AVX512F != 0 && enabled & (F16C | AVX512VL) == 0
}

/// The features of `enabled` whose closure under LLVM's implications
/// (`processors::llvm::IMPLIES`) stays within the others kept and what
/// their own encodings cover ([`covered_by`]), to a fixed point, since one
/// left out may leave out another.
fn llvm_usable(enabled: u128) -> u128 {
    let mut usable = enabled;
    loop {
        let mut next = usable;
        let mut rest = usable;
        while rest != 0 {
            let bit = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            let closure = processors::llvm::IMPLIES[bit];
            let own = covered_by(closure & usable);
            if closure & !(usable | own) != 0 {
                next &= !(1 << bit);
            }
        }
        if next == usable {
            return usable;
        }
        usable = next;
    }
}

/// The features LLVM's processor `name` brings beyond the baseline, by
/// `table.rs` bit; none for a name the table lacks.
fn llvm_cpu_brings(name: &str) -> u128 {
    processors::llvm::CPUS
        .binary_search_by(|&(cpu, _)| cpu.cmp(name))
        .map_or(0, |row| processors::llvm::CPUS[row].1)
}

/// An empty slot of [`FunctionTarget`]'s `named_order`.
const NO_FEATURE: u8 = u8::MAX;

/// What the feature options said, in the order they came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent facts the options decide, each read on its own."
)]
pub(crate) struct X86Features {
    /// The features explicit options left on.
    turned_on:    u128,
    /// The features an explicit option decided, either way: the last
    /// `-march=` has no say in these.
    decided:      u128,
    /// The features of the last `-march=`.
    architecture: u128,
    cpu:          Option<Cpu>,
    /// The last `-march=` names a processor this table doesn't model.
    unknown_cpu:  bool,
    /// The features of [`LENDABLE`] the processor of that `-march=` has.
    ignored_cpu:  u128,
    /// The features every function may borrow whatever the processor: all of
    /// [`LENDABLE`] under `cl` and TCC, which take their intrinsics anywhere.
    lent_always:  u128,
    /// A feature option outside this table turned on AVX, which nothing has
    /// turned off since. Turning off the option's kin leaves AVX on.
    unknown_avx:  bool,
    /// Whether Clang's rules hold where the compilers part, rather than GCC's.
    clang:        bool,
    /// The last of `-mcx16` (true) and `-mno-cx16` (false), which decide
    /// `cmpxchg16b` over the last `-march=`.
    cx16:         Option<bool>,
    /// The processor of the last `-march=` in the identity's option table
    /// ([`processors`]), whose macros replace the target's own; for
    /// `-march=native`, the host's.
    march:        Option<u8>,
    /// The processor of the last `-mtune=` (or GCC's `-mcpu=`), in that
    /// table.
    tune:         Option<u8>,
    /// Clang: the last `-march=` names no processor (`-march=` alone), which
    /// leaves the target without processor macros.
    no_processor: bool,
}

/// The option the GCC and Clang personalities give for a `-march=` or feature
/// option outside the table that is in effect at the end of the command line.
pub(crate) const UNKNOWN_VECTOR_ABI: &str = "--unknown-vector-abi";

/// The option the GCC and Clang personalities give for a `-march=` they
/// ignore that is in effect at the end of the command line, followed by the
/// features of [`LENDABLE`] its processor has, by name, parted by commas.
pub(crate) const LENT_FEATURES: &str = "--lent-x86-features=";

/// The option by which the drivers tell bcc where a `-mG` it does not
/// implement stood among the others, which [`X86Features::restore`] reads
/// (`--restored-x86-feature=abm`).
pub(crate) const RESTORED_FEATURE: &str = "--restored-x86-feature=";

/// The option the clang-cl and `cl` personalities give for the last `/arch:`
/// value clang-cl takes, when no `-march=` replaces it: its features and
/// processor macros, as a `-march=` would give them, from Clang's table.
pub(crate) const MSVC_ARCH: &str = "--msvc-arch=";

/// Whether clang-cl takes `/arch:VALUE` for x86-64.
pub(crate) fn is_msvc_arch(value: &str) -> bool {
    processors::msvc_arch(value).is_some()
}

/// A processor LLVM generates for, apart from baseline `x86-64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cpu {
    V2,
    V3,
    V4,
    /// `-march=native`: the processor running the compiler.
    Native,
    /// The processor of a `target` attribute's `arch=`, by its row in the
    /// processor table.
    Named(u8),
    /// clang-cl's `/arch:` ([`MSVC_ARCH`]): features LLVM's `x86-64` takes
    /// one by one, as for a processor `-march=` names.
    Listed,
}

impl X86Features {
    pub(crate) const NONE: Self = Self {
        turned_on:    0,
        decided:      0,
        architecture: 0,
        cpu:          None,
        unknown_cpu:  false,
        ignored_cpu:  0,
        lent_always:  0,
        unknown_avx:  false,
        clang:        false,
        cx16:         None,
        march:        None,
        tune:         None,
        no_processor: false,
    };

    /// No options yet, under GCC's rules or Clang's.
    const fn for_compiler(clang: bool) -> Self {
        Self {
            clang,
            ..Self::NONE
        }
    }

    /// The features of a command line's `options`. An option with a later
    /// opposite doesn't count at all, as both compilers read them, so `-mavx
    /// -mno-avx` turns nothing on while `-mavx2 -mno-avx` leaves SSE4.2.
    /// [`UNKNOWN_VECTOR_ABI`] is the driver's reading of options it has already
    /// read this way, so no option beside it takes it back. Explicitly turning
    /// off AVX decides how vectors travel whatever an unknown `-march=` holds.
    /// GCC's `prune_options` and Clang's driver.
    pub(crate) fn from_options<'o>(
        options: &(impl Iterator<Item = &'o str> + Clone),
        clang: bool,
    ) -> Self {
        let mut features = Self::for_compiler(clang);
        let (mut avx10_off, mut avx512_on, mut restored) = (false, false, 0);
        for (index, option) in options.clone().enumerate() {
            let overridden = opposite_family(option, clang).is_some_and(|family| {
                options
                    .clone()
                    .skip(index + 1)
                    .any(|later| opposite_family(later, clang) == Some(family))
            });
            if !overridden {
                features.apply(option);
                avx10_off |= matches!(option, "-mno-avx10.1" | "-mno-avx10.1-256");
                let positive = option.strip_prefix(RESTORED_FEATURE).or_else(|| {
                    option
                        .strip_prefix("-m")
                        .filter(|name| !name.starts_with("no-"))
                });
                avx512_on |= positive.is_some_and(|name| name.starts_with("avx512"));
                restored |= positive.map_or(0, |name| restored_bits(name, clang));
            }
        }
        // GCC 14 lets `-mno-avx10.1` (and its `-256` form) take every AVX-512
        // feature that no `-mavx512*` option turned on, once one such option
        // is given ("cannot disable AVX512 instructions when '-mavx512XXX'"),
        // whatever the processor has.
        if !clang && avx10_off && avx512_on {
            let off = FEATURES[index(table::AVX10_1_256)].defaults[0]
                & !(CRC32 | POPCNT)
                & !features.turned_on
                & !restored;
            features.decided |= off;
        }
        if features.decided & AVX != 0 && features.turned_on & AVX == 0 {
            features.unknown_cpu = false;
        }
        features.unknown_avx |= options.clone().any(|option| option == UNKNOWN_VECTOR_ABI);
        features
    }

    /// These features with every one of [`LENDABLE`] there to borrow, for
    /// `cl` and TCC, which take the intrinsics of SSE3 to SSE4.2 in any
    /// function. MSVC: "Intrinsics available on all architectures" leaves
    /// `/arch` to code generation.
    pub(crate) const fn lending_all(self) -> Self {
        Self {
            lent_always: LENDABLE,
            ..self
        }
    }

    /// Reads one option, if it is one of these. A later `-march=` replaces an
    /// earlier one's defaults and leaves the explicit `-m` options alone, as in
    /// both compilers.
    fn apply(&mut self, option: &str) {
        if let Some(architecture) = option.strip_prefix("-march=") {
            self.architecture(architecture);
        } else if let Some(name) = option
            .strip_prefix("-mtune=")
            .or_else(|| option.strip_prefix("-mcpu=").filter(|_| !self.clang))
        {
            // GCC takes its deprecated `-mcpu=` as `-mtune=`; Clang refuses
            // it for x86 ([`processor_option_fault`]).
            self.tune = processors::row(name, self.clang)
                .filter(|&row| processors::macros(row, self.clang, true).is_some());
        } else if let Some(value) = option.strip_prefix(MSVC_ARCH) {
            if let Some(row) = processors::msvc_arch(value) {
                self.cpu = Some(Cpu::Listed);
                self.architecture = processors::get(row, true).features.unwrap_or(0);
                self.march = Some(row);
                self.no_processor = false;
                self.unknown_cpu = false;
                self.ignored_cpu = 0;
            }
        } else if matches!(option, "-mcx16" | "-mno-cx16") {
            self.cx16 = Some(option == "-mcx16");
        } else if let Some(names) = option.strip_prefix(LENT_FEATURES) {
            self.ignored_cpu = names
                .split(',')
                .filter_map(|name| find(name, LENDABLE))
                .fold(0, |lent, bit| lent | bit);
        } else if let Some(name) = option.strip_prefix(RESTORED_FEATURE) {
            self.restore(name);
        } else if let Some(name) = option.strip_prefix("-m")
            && self.machine(name, COMMAND_LINE_MASK, DISABLED).is_none()
        {
            self.restore(name);
            if turns_on_avx(name) {
                self.unknown_avx = true;
            }
        }
    }

    /// Reads `-mG`, a feature bcc does not implement (`-mabm`, `-mapxf`):
    /// what G and what it needs (the features GCC's `-mG` sets, and those
    /// LLVM implies from Clang's `+G`) any earlier `-mno-` option turned off
    /// go back to the processor's state, as both compilers turn them on
    /// again, while what else that option took stays off, and so does what
    /// G brings only by default where an option decided it: GCC's
    /// `-march=icelake-server -mno-lzcnt -mabm` has no LZCNT, and
    /// `-march=amdfam10 -mno-abm -mabm` keeps it, ABM's default. A `-mG` and
    /// a `-mno-G` on either side cancel the earlier one ([`opposite_family`]),
    /// as GCC prunes them and Clang keeps a name's last option. bcc turns on
    /// nothing the processor lacks, having no macros for G: GCC's AVX10.1 of
    /// 256 bits needs AVX2 and brings AVX-512 only by default, so
    /// `-march=knl -mno-avx -mavx10.1-256` gets AVX2 back and no AVX-512,
    /// whose 256-bit-only form bcc cannot give LLVM.
    fn restore(&mut self, name: &str) {
        self.decided &= !restored_bits(name, self.clang);
    }

    /// Reads a `target` attribute's `text`, which [`target_attribute_faults`]
    /// found nothing wrong with, over these features, as far as a NUL, as GCC
    /// reads a C string.
    /// GCC manual, "x86 Function Attributes", `target`; Clang Attributes
    /// Reference, "target".
    pub(crate) fn target_attribute(self, text: &str) -> FunctionTarget {
        let mut target = FunctionTarget {
            features:          self,
            named:             0,
            named_order:       [NO_FEATURE; 4],
            tune:              None,
            baseline_off:      0,
            general_regs_only: false,
            x87_math:          false,
            rebuilds:          false,
        };
        // GCC reads a `target` over the command line's options as they
        // came out, a feature `-march=` brought by default included: CRC32
        // stays after `no-sse4.2`, EVEX512 after `knl`'s `no-avx512f`
        // (`tests/fixtures/x86_processors/gcc-pragma.list`).
        target.settle();
        target.read(text);
        target
    }

    fn architecture(&mut self, architecture: &str) {
        // A processor the identity's compiler takes after `-march=`: its
        // features, as that compiler gives them (`table.rs`), or, for one
        // `table.rs` has none for (GCC's `knl`, which its `arch=` refuses),
        // those its `-march=` macros name.
        let taken = !matches!(
            architecture,
            "x86-64-v2" | "x86-64-v3" | "x86-64-v4" | "native"
        ) && !BASELINE_ARCHITECTURES.contains(&architecture)
            && matches!(
                processors::choice(architecture, self.clang, false),
                processors::Choice::Macros(_)
            );
        let own = processors::row(architecture, self.clang)
            .and_then(|row| processors::get(row, self.clang).features);
        let named = processor(architecture, self.clang, false)
            .map(|row| {
                (
                    row,
                    PROCESSORS[usize::from(row)].features[usize::from(self.clang)],
                )
            })
            .or_else(|| {
                let row = PROCESSORS
                    .iter()
                    .position(|known| known.name == architecture)?;
                // EVEX512 comes with these processors' AVX512F by default,
                // and `-mno-avx512f` takes it away, as in GCC.
                let own = own? & !self.evex512_by_default(own?);
                Some((u8::try_from(row).ok()?, own))
            })
            .filter(|_| taken);
        let (cpu, features) = match architecture {
            | "x86-64-v2" => (Some(Cpu::V2), V2 | self.architecture_crc32()),
            | "x86-64-v3" => (Some(Cpu::V3), V3 | self.architecture_crc32()),
            | "x86-64-v4" => (Some(Cpu::V4), V4 | self.architecture_crc32()),
            | "native" => (Some(Cpu::Native), self.native_features()),
            | _ => match named {
                | Some((row, features)) =>
                    (Some(Cpu::Named(row)), self.processor_features(features)),
                | None => (None, 0),
            },
        };
        self.cpu = cpu;
        self.architecture = features;
        self.march = if architecture == "native" {
            native_name().and_then(|name| processors::row(name, self.clang))
        } else {
            processors::row(architecture, self.clang)
        }
        .filter(|&row| processors::macros(row, self.clang, false).is_some());
        self.no_processor = self.clang && architecture.is_empty();
        self.unknown_cpu =
            !BASELINE_ARCHITECTURES.contains(&architecture) && cpu.is_none() && !self.no_processor;
        // A processor bcc doesn't generate code for keeps the features up to
        // SSE4.2 it has for intrinsics; one the table doesn't know, all of
        // them.
        self.ignored_cpu = if self.unknown_cpu {
            processor(architecture, self.clang, false).map_or(LENDABLE, |row| {
                PROCESSORS[usize::from(row)].features[usize::from(self.clang)] & LENDABLE
            })
        } else {
            0
        };
    }

    /// Reads `name`, what follows `-m` or a part of a `target` attribute, if it
    /// names a feature of `allowed`: the feature, and whether it is on.
    fn machine(&mut self, name: &str, allowed: u128, off_allowed: u128) -> Option<(u128, bool)> {
        let compiler = usize::from(self.clang);
        if let Some(bit) = find(name, allowed) {
            let on = bit | FEATURES[index(bit)].needs[compiler];
            self.turned_on |= on;
            self.decided |= on;
            Some((bit, true))
        } else if let Some(bit) = name
            .strip_prefix("no-")
            .and_then(|name| find_off(name, off_allowed))
        {
            let mut off = bit | what_needs(bit, compiler);
            // A feature LLVM does not know is, in Clang, an alias for those
            // it needs (`apxf` for `egpr`, `ndd` and the rest of APX), and
            // turning it off turns them off.
            if self.clang && FEATURES[index(bit)].llvm.is_none() {
                off |= FEATURES[index(bit)].needs[compiler];
            }
            self.turned_on &= !off;
            self.decided |= off;
            // What turns on AVX beyond the table needs what these turn off.
            if off & AVX != 0 {
                self.unknown_avx = false;
            }
            Some((bit, false))
        } else {
            None
        }
    }

    /// Whether a `target` attribute's `text` changes how vectors of 32 bytes
    /// and more travel from what these options give.
    pub(crate) fn target_changes_vector_abi(self, target: &FunctionTarget) -> bool {
        self.target_vector_threshold(target).is_some()
    }

    /// The smallest vector, in bytes, whose convention a `target` attribute
    /// changes from what these options give: 32 where it turns AVX on or off
    /// (or reads an option bcc only warns about), 64 where it changes only
    /// AVX512F, which moves 64-byte vectors alone to ZMM registers.
    pub(crate) fn target_vector_threshold(self, target: &FunctionTarget) -> Option<u64> {
        let changed = target.features;
        if changed.avx() != self.avx() || changed.unknown_vector_abi() != self.unknown_vector_abi()
        {
            Some(32)
        } else if changed.avx512() != self.avx512() {
            Some(64)
        } else {
            None
        }
    }

    /// Whether a `target` attribute turns on AVX, AVX512F or both where
    /// these options leave them off, and turns neither off nor changes
    /// anything else about how vectors travel: the function's vectors then
    /// travel as its own compiler passes them.
    pub(crate) fn target_turns_vectors_on(self, target: &FunctionTarget) -> bool {
        let changed = target.features;
        (changed.avx() && !self.avx() || changed.avx512() && !self.avx512())
            && (changed.avx() || !self.avx())
            && (changed.avx512() || !self.avx512())
            && changed.unknown_vector_abi() == self.unknown_vector_abi()
    }

    /// The features in effect: those explicitly turned on, the processor's
    /// that no option decided, and what those bring by default.
    const fn enabled(self) -> u128 {
        let compiler = self.clang as usize;
        let mut enabled = self.turned_on | (self.architecture & !self.decided);
        let mut rest = enabled;
        while rest != 0 {
            let bit = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            enabled |= FEATURES[bit].defaults[compiler] & !self.decided;
        }
        enabled
    }

    /// The [`LENT_FEATURES`] option that tells bcc what an ignored `-march=`
    /// lends, which the personalities give after the options bcc reads.
    pub(crate) fn lent_features_option(self) -> Option<impl fmt::Display> {
        let lent = self.ignored_cpu;
        (lent != 0).then(move || {
            fmt::from_fn(move |f| {
                f.write_str(LENT_FEATURES)?;
                let mut names = FEATURES
                    .iter()
                    .enumerate()
                    .filter(|&(bit, _)| lent >> bit & 1 != 0)
                    .map(|(_, feature)| feature.name);
                if let Some(first) = names.next() {
                    f.write_str(first)?;
                }
                names.try_for_each(|name| write!(f, ",{name}"))
            })
        })
    }

    /// Whether a function may borrow any feature: its code may then differ
    /// from the command line's.
    pub(crate) const fn lends(self) -> bool {
        self.lendable() != 0
    }

    /// The features of [`LENDABLE`] a function may borrow: those lent that no
    /// explicit option turned off.
    const fn lendable(self) -> u128 {
        (self.ignored_cpu | self.lent_always) & !self.decided
    }

    /// The features a function's intrinsics and builtins may use: those in
    /// effect and those it may borrow.
    const fn usable(self) -> u128 {
        self.enabled() | self.lendable()
    }

    /// A processor's `features` as the defaults of `-march=` or `arch=`:
    /// under GCC without CRC32 where SSE4.2 brings it, which no GCC processor
    /// has of its own, so that `-mno-sse4.2` takes it away, as in GCC
    /// (`tests/fixtures/x86_processors/gcc-without.list`). `table.rs`'s rows
    /// have none already (they keep a processor's own features); the host's
    /// under `-march=native` may. Clang's processors have CRC32 of their
    /// own.
    const fn processor_features(self, features: u128) -> u128 {
        if !self.clang && features & SSE4_2 != 0 && FEATURES[index(SSE4_2)].defaults[0] & CRC32 != 0
        {
            features & !CRC32
        } else {
            features
        }
    }

    /// EVEX512 where GCC's AVX512F brings it by default to a processor of
    /// `features`, else nothing; the processors whose `-march=` macros alone
    /// tell their features (`knl`, `knm`) have it only so.
    const fn evex512_by_default(self, features: u128) -> u128 {
        if !self.clang
            && features & AVX512F != 0
            && FEATURES[index(AVX512F)].defaults[0] & EVEX512 != 0
        {
            EVEX512
        } else {
            0
        }
    }

    /// The host's features as `-march=native`'s defaults, by the rules of a
    /// named processor ([`Self::processor_features`]): the host's SSE4.2
    /// brings CRC32, its own in Clang and a default in GCC, and its AVX512F
    /// EVEX512, its own in GCC, so `-mno-sse4.2` keeps `__CRC32__` in Clang
    /// and `-mno-avx512f` `__EVEX512__` in GCC, as both compilers do.
    fn native_features(self) -> u128 {
        let mut host = native();
        if host & SSE4_2 != 0 {
            host |= CRC32;
        }
        if !self.clang && host & AVX512F != 0 {
            host |= EVEX512;
        }
        self.processor_features(host)
    }

    /// `-march=x86-64-v2` has CRC32 of its own in Clang, and from SSE4.2 alone
    /// in GCC.
    const fn architecture_crc32(self) -> u128 {
        if self.clang { CRC32 } else { 0 }
    }

    /// The features the processor name LLVM's target machine gets brings
    /// (`x86-64-v3`, the host's under `-march=native`), beyond the baseline;
    /// a named processor's or `/arch:`'s features reach it one by one.
    pub(crate) fn llvm_cpu_brings(self) -> u128 {
        match self.cpu {
            | Some(Cpu::V2) => llvm_cpu_brings("x86-64-v2"),
            | Some(Cpu::V3) => llvm_cpu_brings("x86-64-v3"),
            | Some(Cpu::V4) => llvm_cpu_brings("x86-64-v4"),
            | Some(Cpu::Native) => native_name().map_or(0, llvm_cpu_brings),
            | Some(Cpu::Named(_) | Cpu::Listed) | None => 0,
        }
    }

    pub(crate) const fn cpu(self) -> Option<Cpu> {
        self.cpu
    }

    /// Whether vectors of 32 bytes travel whole in YMM registers.
    /// System V AMD64 psABI §3.2.3, "Classification", rule 1, `__m256`.
    pub(crate) const fn avx(self) -> bool {
        self.enabled() & AVX != 0
    }

    /// Whether the code converts `_Float16` through libgcc ([`half_libcalls`]).
    pub(crate) const fn half_libcalls(self) -> bool {
        half_libcalls(self.enabled())
    }

    /// Whether the code may use the FMA instructions.
    pub(crate) const fn fma(self) -> bool {
        self.enabled() & FMA != 0
    }

    /// Whether another compiler given these options would pass vectors of 32
    /// bytes or wider differently from what this table knows: a `-march=` or
    /// feature option bcc only warns about. The smallest vector whose
    /// convention bcc doesn't know, in bytes.
    pub(crate) const fn unknown_vector_abi(self) -> Option<u64> {
        if self.unknown_cpu || self.unknown_avx {
            Some(32)
        } else {
            None
        }
    }

    /// Whether AVX-512VL gives the 16- and 32-byte forms of the EVEX
    /// instructions, which reach `%xmm16`-`%xmm31` for those widths.
    pub(crate) const fn avx512vl(self) -> bool {
        self.enabled() & AVX512VL != 0
    }

    /// Whether vectors of 64 bytes travel whole in ZMM registers.
    /// System V AMD64 psABI §3.2.3, "Classification", rule 1, `__m512`.
    pub(crate) const fn avx512(self) -> bool {
        self.enabled() & AVX512F != 0
    }

    /// [`Self::macros`] and the baseline's ([`FunctionTarget::pragma_macros`]).
    pub(crate) fn pragma_macros(self) -> impl Iterator<Item = &'static str> {
        self.macros()
            .chain(BASELINE_MACROS.iter().map(|&(_, name)| name))
            .chain(self.processor_macro_set())
    }

    /// The processor macros these options leave defined: the target
    /// definitions' own without `-march=`, the processor's with one
    /// ([`Self::processor_macros`]), which GCC's `#pragma GCC target`
    /// changes as it changes the features.
    fn processor_macro_set(self) -> impl Iterator<Item = &'static str> {
        let (removed, added) = self.processor_macros();
        let base = if removed.is_empty() {
            processors::base(self.clang)
        } else {
            &[]
        };
        base.iter().copied().chain(added)
    }

    /// The macros of the features in effect that the command line implements,
    /// and GCC's `__EVEX256__`, which it defines with AVX512VL's 256-bit EVEX
    /// forms (`ix86_target_macros_internal`). The feature macros bcc leaves
    /// out, and why, are `tests/fixtures/x86_processors/macro-gaps.list`.
    pub(crate) fn macros(self) -> impl Iterator<Item = &'static str> {
        let enabled = self.enabled();
        let evex256 = !self.clang && enabled & AVX512VL != 0;
        COMMAND_LINE
            .into_iter()
            .filter(move |&bit| enabled & bit != 0)
            .map(|bit| FEATURES[index(bit)].macro_name)
            .chain(evex256.then_some("__EVEX256__"))
    }

    /// The baseline macro these options take away: Clang's `__FXSR__`, with no
    /// processor at all (`-march=` alone).
    pub(crate) const fn baseline_removed(self) -> Option<&'static str> {
        if self.no_processor {
            Some("__FXSR__")
        } else {
            None
        }
    }

    /// The processor macros these options change in the target definitions:
    /// those to undefine, and those to define. Clang's `-march=` replaces the
    /// target's (`__k8`, `__k8__`, `__tune_k8__`) with its processor's, and
    /// its `-mtune=` changes none; GCC's `-march=` replaces them with its
    /// processor's own and the tuning macros of the last `-mtune=`, or of
    /// that processor, and a `-mtune=` alone adds its tuning macros.
    /// GCC's `ix86_target_macros_internal`; Clang's
    /// `X86TargetInfo::getTargetDefines` (`clang/lib/Basic/Targets/X86.cpp`).
    pub(crate) fn processor_macros(
        self,
    ) -> (&'static [&'static str], impl Iterator<Item = &'static str>) {
        let clang = self.clang;
        let removed = if self.march.is_some() || self.no_processor {
            processors::base(clang)
        } else {
            &[]
        };
        let arch = self
            .march
            .and_then(|row| processors::macros(row, clang, false))
            .unwrap_or_default();
        // GCC tunes for `-march=`'s processor, but for `generic` after
        // `-march=x86-64`, which names no processor of its own.
        let march_tune = self
            .march
            .filter(|&row| processors::get(row, clang).name != "x86-64");
        let tune = if clang {
            None
        } else {
            self.tune
                .or(march_tune)
                .and_then(|row| processors::macros(row, clang, true))
        };
        (
            removed,
            arch.iter().chain(tune.unwrap_or_default()).copied(),
        )
    }

    /// Whether code may use fused multiply-add, which GCC announces with its
    /// `__FP_FAST_FMA` macros: AVX512F has its own FMA instructions, and
    /// AMD's FMA4 (`-march=bdver1`) its four-operand ones.
    pub(crate) const fn fast_fma(self) -> bool {
        self.enabled() & (FMA | FMA4 | AVX512F) != 0
    }

    /// Whether the processor has `cmpxchg16b`, which both compilers announce
    /// with a macro for every `-march=` from `x86-64-v2` on, and for
    /// `-mcx16`, unless `-mno-cx16` comes last. GCC manual, "x86 Options",
    /// `-mcx16`.
    pub(crate) fn has_compare_and_swap_16(self) -> bool {
        match (self.cx16, self.cpu) {
            | (Some(cx16), _) => cx16,
            // A named processor has it as the compiler's table says: not the
            // first K8s (`athlon-fx`).
            | (None, Some(Cpu::Named(_) | Cpu::Listed)) => self
                .march
                .is_some_and(|row| processors::get(row, self.clang).cx16),
            | (None, cpu) => cpu.is_some(),
        }
    }

    /// LLVM's feature string for the command line, written into `buffer`,
    /// which is long enough for every feature at once. An explicit `-mno-avx`
    /// names `-avx`, since the processor may have it: LLVM takes what needs a
    /// feature along with it, and what `-march=` turned on is what the features
    /// turned on say.
    pub(crate) fn llvm_features(self, buffer: &mut [u8; LLVM_FEATURES_BYTES]) -> &CStr {
        let mut length = 0;
        let enabled = self.enabled();
        // Closed under LLVM's implications ([`llvm_list`]): what LLVM may
        // be given on, and what it must be told is off.
        let (on, off) = llvm_list(enabled, self.decided & !enabled, self.llvm_cpu_brings());
        let mut push = |sign: &[u8], bit: u128| {
            let name = FEATURES[index(bit)].llvm.unwrap_or_default();
            for byte in [sign, name.as_bytes(), b","].concat_bytes() {
                buffer[length] = byte;
                length += 1;
            }
        };
        for bit in COMMAND_LINE {
            if off & bit != 0 {
                push(b"-", bit);
            } else if on & bit != 0 {
                push(b"+", bit);
            }
        }
        // What the processor name brings beyond those, which the
        // identity's compiler has off (`cx16` is decided below).
        let mut rest = off & !COMMAND_LINE_MASK & !CX16;
        while rest != 0 {
            let bit = rest.isolate_lowest_one();
            rest &= rest - 1;
            if FEATURES[index(bit)].llvm.is_some() {
                push(b"-", bit);
            }
        }
        // `cmpxchg16b`, which LLVM inlines 16-byte atomics with: as asked,
        // or as a named processor has it, which LLVM's `x86-64` lacks.
        let named_cx16 =
            matches!(self.cpu, Some(Cpu::Named(_) | Cpu::Listed)) && self.has_compare_and_swap_16();
        if let Some(cx16) = self.cx16.or(named_cx16.then_some(true)) {
            let sign: &[u8] = if cx16 { b"+" } else { b"-" };
            for byte in [sign, &b"cx16"[..], b","].concat_bytes() {
                buffer[length] = byte;
                length += 1;
            }
        }
        // The last comma becomes the terminator.
        let end = length.saturating_sub(1);
        buffer[end] = 0;
        CStr::from_bytes_with_nul(&buffer[..=end]).expect("a feature name holds no NUL")
    }
}

/// A function's features: the command line's with its `target` attribute read
/// over them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FunctionTarget {
    features:          X86Features,
    /// The features the attribute itself turned on.
    named:             u128,
    /// The first of them, by their bit, in the order the attribute names
    /// them ([`NO_FEATURE`] past the last), which Clang checks first when it
    /// refuses to inline an `always_inline` function.
    named_order:       [u8; 4],
    /// The processor of `tune=`, by its row in the processor table.
    tune:              Option<u8>,
    /// The baseline features the attribute leaves off, by their bit in
    /// [`BASELINE`]'s order, which bcc does not compile.
    baseline_off:      u8,
    /// The attribute asks for general registers only, which bcc does not
    /// compile either.
    general_regs_only: bool,
    /// GCC's last `fpmath=` asks for floating arithmetic in x87 registers,
    /// with their excess range and precision, which bcc does not compile.
    x87_math:          bool,
    /// The last `target` line turned off a feature of [`REBUILDING`]: GCC
    /// builds the options anew even where they come out as the command
    /// line's ([`Self::is_command_line`]).
    rebuilds:          bool,
}

impl FunctionTarget {
    /// Reads `text` part by part, in order.
    /// GCC's `#pragma GCC target` lines, which the pragmas' list in force
    /// parts by new-lines, each read as GCC reads one pragma: the defaults
    /// of what one line turned on stay on after it ([`Self::settle`]).
    fn read(&mut self, text: &str) {
        let text = text.split('\0').next().unwrap_or(text);
        for (index, line) in text.split('\n').enumerate() {
            if index != 0 {
                self.settle();
            }
            self.read_line(line);
        }
    }

    /// GCC settles the options after each `target` it reads
    /// (`ix86_option_override_internal`), so that a feature an option
    /// brought by default (POPCNT and CRC32 with SSE4.2) is on from then
    /// on, as though turned on, and a later `no-sse4.2` leaves it on.
    /// Clang reads one attribute's text, and settles nothing.
    fn settle(&mut self) {
        if !self.features.clang {
            self.features.turned_on = self.features.enabled();
        }
    }

    fn read_line(&mut self, text: &str) {
        let clang = self.features.clang;
        self.rebuilds = false;
        for part in parts(text, clang) {
            // GCC 14 reads `no-sse4` in a `target` or pragma as `sse4`, SSE4.2
            // on (its `OPT_msse4` handler ignores the negation), and emits
            // `popcnt` and `crc32` there; its command line's `-mno-sse4`
            // turns SSE4.1 off ([`opposite_family`]).
            let part = if !clang && part == "no-sse4" {
                "sse4"
            } else {
                part
            };
            let (negated, name) = match part.strip_prefix("no-") {
                | Some(name) => (true, name),
                | None => (false, part),
            };
            self.rebuilds |= negated && REBUILDING.contains(&name);
            if let Some(name) = name.strip_prefix("arch=") {
                if let Some(row) = processor(processor_name(name, clang), clang, false) {
                    self.arch(row);
                }
            } else if let Some(name) = name.strip_prefix("tune=") {
                if let Some(row) = processor(processor_name(name, clang), clang, true) {
                    self.tune = Some(row);
                    self.features.tune = processors::row(PROCESSORS[usize::from(row)].name, clang)
                        .filter(|&row| processors::macros(row, clang, true).is_some());
                }
            } else if name == "general-regs-only" {
                self.general_regs_only = !negated;
            } else if let Some(value) = name.strip_prefix("fpmath=") {
                // GCC reads `no-fpmath=` as `fpmath=`; Clang ignores an
                // attribute with any `fpmath=`.
                self.x87_math = !clang && value != "sse";
            } else if let Some(at) = BASELINE.iter().position(|&baseline| baseline == name) {
                self.baseline(at, negated);
                // Turning SSE or SSE2 off turns off SSE3 and what needs it,
                // as GCC 14's `OPTION_MASK_ISA_SSE2_UNSET` does; AES,
                // PCLMUL, SHA and the general-register features stay
                // (`tests/fixtures/preprocessing/gcc-target-pragma.matrix`).
                if negated && matches!(name, "sse" | "sse2") {
                    _ = self.features.machine("no-sse3", ALL_FEATURES, ALL_FEATURES);
                    self.named &= self.features.turned_on;
                }
            } else {
                match self.features.machine(part, ALL_FEATURES, ALL_FEATURES) {
                    | Some((bit, true)) => {
                        self.named |= bit;
                        let bit = u8::try_from(index(bit)).unwrap_or(NO_FEATURE);
                        if !self.named_order.contains(&bit)
                            && let Some(slot) = self
                                .named_order
                                .iter_mut()
                                .find(|slot| **slot == NO_FEATURE)
                        {
                            *slot = bit;
                        }
                    },
                    | Some((_, false)) => self.named &= self.features.turned_on,
                    | None => {},
                }
            }
        }
    }

    /// A baseline feature, by its index in [`BASELINE`], turned off or back
    /// on; a later part may restore what an earlier one turned off. SSE2
    /// needs SSE, so turning SSE off turns SSE2 off and turning SSE2 on
    /// turns SSE on.
    fn baseline(&mut self, at: usize, off: bool) {
        let sse = 3;
        let mut bits = 1u8 << at;
        if off && at == sse {
            bits |= 1 << (sse + 1);
        } else if !off && at == sse + 1 {
            bits |= 1 << sse;
        }
        if off {
            self.baseline_off |= bits;
        } else {
            self.baseline_off &= !bits;
        }
    }

    /// `arch=` names the processor in table row `row`: its features become
    /// the defaults, and in GCC every feature an option decided before is
    /// forgotten, as `ix86_valid_target_attribute_inner_p` clears them.
    fn arch(&mut self, row: u8) {
        let features = &mut self.features;
        let compiler = usize::from(features.clang);
        features.cpu = Some(Cpu::Named(row));
        // The processor's own features: `table.rs` leaves out those GCC gives
        // it only as another feature's default (LZCNT with ABM on `amdfam10`,
        // EVEX512 with AVX512F on `x86-64-v4`), which `enabled` adds unless
        // an option decides them.
        let own = PROCESSORS[usize::from(row)].features[compiler];
        features.architecture = features.processor_features(own);
        features.unknown_cpu = false;
        features.ignored_cpu = 0;
        // The processor's macros, and its tuning unless a `tune=` follows,
        // as GCC sets the tuning of an `arch=` without one.
        features.march = processors::row(PROCESSORS[usize::from(row)].name, features.clang);
        features.no_processor = false;
        features.tune = None;
        if !features.clang {
            features.turned_on = 0;
            features.decided = 0;
            features.unknown_avx = false;
            self.named = 0;
            self.named_order = [NO_FEATURE; 4];
            self.baseline_off = 0;
        }
    }

    /// These features with GCC's next `target` attribute of the same
    /// declaration, `text`, read over them.
    pub(crate) fn extended(&self, text: &str) -> Self {
        let mut target = *self;
        target.settle();
        target.read(text);
        target
    }

    /// [`Self::macros`] and the baseline's, `__MMX__`, `__FXSR__`,
    /// `__SSE__` and `__SSE2__` with the `__SSE_MATH__` pair, which the
    /// predefined table holds and GCC removes where `#pragma GCC target`
    /// turns their feature off.
    pub(crate) fn pragma_macros(&self) -> impl Iterator<Item = &'static str> {
        let off = self.baseline_off;
        self.macros()
            .chain(
                BASELINE_MACROS
                    .iter()
                    .filter(move |&&(at, _)| off >> at & 1 == 0)
                    .map(|&(_, name)| name),
            )
            .chain(self.features.processor_macro_set())
    }

    /// Whether bcc refuses to compile the function: the attribute turns off
    /// x87, MMX, FXSR, SSE or SSE2, which every x86-64 function bcc compiles
    /// may use, or asks for general registers only.
    pub(crate) const fn refused(&self) -> bool {
        self.baseline_off != 0 || self.general_regs_only
    }

    /// Whether the attribute asks GCC for floating arithmetic in x87
    /// registers (`fpmath=387`, `sse+387` or `both`), which bcc refuses
    /// rather than compute with SSE's narrower intermediate results. GNU
    /// extension: GCC manual, "x86 Function Attributes", `fpmath=`, and
    /// "x86 Options", `-mfpmath`. C99: §5.2.4.2.2 paragraph 8, pp. 24-25;
    /// PDF pp. 36-37, lets an implementation evaluate floating operations to
    /// a wider range and precision (`FLT_EVAL_METHOD`), as x87 registers do.
    pub(crate) const fn x87_math(&self) -> bool {
        self.x87_math
    }

    /// Whether the attribute keeps AVX512F but turns off GCC's EVEX512, its
    /// 512-bit vectors, which bcc refuses rather than compile AVX-512 code
    /// of 256 bits only. GCC manual, "x86 Options", `-mevex512`.
    pub(crate) const fn without_evex512(&self) -> bool {
        let features = self.features;
        let enabled = features.enabled();
        !features.clang
            && features.decided & EVEX512 != 0
            && enabled & EVEX512 == 0
            && enabled & AVX512F != 0
    }

    /// The macros of the features in effect that the command line
    /// implements, as GCC defines them where `#pragma GCC target` sets
    /// these features.
    pub(crate) fn macros(&self) -> impl Iterator<Item = &'static str> {
        self.features.macros()
    }

    /// Whether this target leaves every option as `command_line` has it: the
    /// same features in effect, no processor of its own, and no baseline,
    /// register or `fpmath=` request, whatever it named explicitly, but for
    /// the features GCC rebuilds the options for ([`REBUILDING`]). GCC
    /// builds no options of its own for such a `target`, a declaration's or
    /// a pragma's, and the earlier ones stay in force
    /// (`ix86_valid_target_attribute_tree` returns none).
    pub(crate) const fn is_command_line(&self, command_line: X86Features) -> bool {
        !self.rebuilds
            && self.features.enabled() == command_line.enabled()
            && matches!(
                (self.features.cpu, command_line.cpu),
                (None, None)
                    | (Some(Cpu::V2), Some(Cpu::V2))
                    | (Some(Cpu::V3), Some(Cpu::V3))
                    | (Some(Cpu::V4), Some(Cpu::V4))
                    | (Some(Cpu::Native), Some(Cpu::Native))
            )
            && self.tune.is_none()
            && self.baseline_off == 0
            && !self.general_regs_only
            && !self.x87_math
    }

    /// What the back ends read.
    pub(crate) fn code(&self) -> CodeFeatures {
        let mut enabled = self.features.enabled();
        let mut disabled = self.features.decided & !enabled;
        // The command line's `-mcx16` or `-mno-cx16` holds in every
        // function whose attribute does not decide `cx16` itself, as in
        // both compilers; else the processor's `cmpxchg16b`, as the target
        // machine has it, so that a function and the ones it inlines agree.
        if self.features.decided & CX16 == 0 {
            match self.features.cx16 {
                | Some(true) => enabled |= CX16,
                | Some(false) => {
                    enabled &= !CX16;
                    disabled |= CX16;
                },
                | None =>
                    if self.features.has_compare_and_swap_16() {
                        enabled |= CX16;
                    },
            }
        }
        CodeFeatures {
            enabled,
            disabled,
            cpu: match self.features.cpu {
                | Some(Cpu::Named(row)) => Some(row),
                | _ => None,
            },
            tune: self.tune,
        }
    }

    /// The feature the x86 builtin `name` needs, as Clang measured it, when
    /// this function lacks it: `Err` with its name when the function may not
    /// use it, else what the function borrows to use it.
    pub(crate) fn builtin_feature(&self, name: &str) -> Result<LentFeatures, &'static str> {
        let Ok(row) = BUILTINS.binary_search_by(|&(builtin, _)| builtin.cmp(name)) else {
            return Ok(LentFeatures::NONE);
        };
        let bit = BUILTINS[row].1;
        let compiler = usize::from(self.features.clang);
        self.borrow(bit | FEATURES[index(bit)].needs[compiler], bit)
    }

    /// What this function lacks of what `callee` uses: `Err` with the first
    /// feature it may not use, which Clang names when it refuses to inline an
    /// `always_inline` function, one the callee's attribute itself named if
    /// there is one; else what the function borrows to use the rest.
    pub(crate) fn callee_features(&self, callee: &Self) -> Result<LentFeatures, &'static str> {
        let used = callee.features.enabled();
        let lacking = used & !self.features.enabled();
        if self.features.clang
            && lacking & !self.features.lendable() != 0
            && let Some(name) = callee.clang_first(lacking)
        {
            return Err(name);
        }
        let missing = used & !self.features.usable();
        let first = if missing & callee.named != 0 {
            missing & callee.named
        } else {
            missing
        };
        self.borrow(used, first)
    }

    /// The feature of `lacking` Clang names first when it refuses to inline
    /// this function: those the attribute named, as it named them, then those
    /// of its `arch=` in Clang's order (`processors::Row::inline`), by LLVM's
    /// names; `None` past those. Clang's `CodeGenFunction::checkTargetFeatures`
    /// (`clang/lib/CodeGen/CodeGenFunction.cpp`) walks the attribute's
    /// features, then the callee's feature map.
    fn clang_first(&self, lacking: u128) -> Option<&'static str> {
        let llvm = |bit: usize| FEATURES[bit].llvm.unwrap_or(FEATURES[bit].name);
        let named = self
            .named_order
            .iter()
            .filter(|&&bit| bit != NO_FEATURE)
            .map(|&bit| usize::from(bit))
            .find(|&bit| lacking & self.named & 1 << bit != 0)
            .map(llvm);
        let order = match self.features.cpu {
            | Some(Cpu::Named(row)) => processors::row(PROCESSORS[usize::from(row)].name, true)
                .map_or(&[][..], |row| processors::get(row, true).inline),
            | _ => &[],
        };
        named.or_else(|| {
            order.iter().copied().find(|&name| {
                FEATURES
                    .iter()
                    .position(|feature| feature.llvm == Some(name))
                    .is_some_and(|bit| lacking & 1 << bit != 0)
            })
        })
    }

    /// What this function lacks of the code of `callee`, an `always_inline`
    /// function expanded into it, which may have borrowed features of its
    /// own: `Err` with the first feature it may not use, else what it borrows
    /// to use the rest.
    pub(crate) fn inlined_code(&self, callee: &CodeFeatures) -> Result<LentFeatures, &'static str> {
        let features = self.features;
        self.borrow(
            callee.enabled,
            callee.enabled & !features.enabled() & !features.lendable(),
        )
    }

    /// The features of `used` this function lacks, which it borrows, or
    /// `Err` with the first of `first` when one of those it may not use.
    fn borrow(&self, used: u128, first: u128) -> Result<LentFeatures, &'static str> {
        let lacking = used & !self.features.enabled();
        if lacking & !self.features.lendable() == 0 {
            Ok(LentFeatures(lacking))
        } else {
            let first = if first & lacking != 0 {
                first & lacking
            } else {
                lacking
            };
            Err(FEATURES[first.trailing_zeros() as usize].name)
        }
    }
}

/// Features a function's code borrows to run the intrinsics and builtins it
/// calls, from those the command line lends ([`LENDABLE`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LentFeatures(u128);

impl LentFeatures {
    pub(crate) const NONE: Self = Self(0);

    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// What a function's code may use, as the IR and the back ends keep it: the
/// features on and those explicitly off, and the processors of `arch=` and
/// `tune=`, by their rows in the processor table. LLVM takes the rest from
/// the command line's processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct CodeFeatures {
    enabled:  u128,
    disabled: u128,
    cpu:      Option<u8>,
    tune:     Option<u8>,
}

impl CodeFeatures {
    /// Whether the code converts `_Float16` through libgcc ([`half_libcalls`]).
    pub(crate) const fn half_libcalls(&self) -> bool {
        half_libcalls(self.enabled)
    }

    /// Whether the code may use AVX instructions.
    pub(crate) const fn avx(&self) -> bool {
        self.enabled & AVX != 0
    }

    /// Whether the code passes 64-byte vectors whole in ZMM registers.
    pub(crate) const fn avx512(&self) -> bool {
        self.enabled & AVX512F != 0
    }

    /// Whether the code may use the FMA instructions.
    pub(crate) const fn fma(&self) -> bool {
        self.enabled & FMA != 0
    }

    /// These features with those `lent` on as well.
    pub(crate) const fn with(self, lent: LentFeatures) -> Self {
        Self {
            enabled: self.enabled | lent.0,
            ..self
        }
    }

    /// Whether this function's code may use everything `callee`'s does, so
    /// that the callee may be expanded into it, as LLVM's `areInlineCompatible`
    /// compares the subtargets' features.
    pub(crate) const fn includes(&self, callee: &Self) -> bool {
        callee.enabled & !self.enabled == 0
    }

    /// LLVM's names of the features on (`true`) and explicitly off, in table
    /// order; GCC's features without an LLVM name are left out.
    /// LLVM's names of the features on (`true`) and off, closed under
    /// LLVM's implications over the processor LLVM gets ([`llvm_list`]):
    /// the `arch=` one, else the machine's, whose features `machine` says
    /// ([`X86Features::llvm_cpu_brings`]).
    pub(crate) fn llvm_features(
        &self,
        machine: u128,
    ) -> impl Iterator<Item = (bool, &'static str)> {
        let brings = self.cpu.map_or(machine, |row| {
            llvm_cpu_brings(PROCESSORS[usize::from(row)].llvm.unwrap_or("x86-64"))
        });
        let (on, off) = llvm_list(self.enabled, self.disabled, brings);
        FEATURES
            .iter()
            .enumerate()
            .filter_map(move |(bit, feature)| {
                let off = off >> bit & 1 != 0;
                let on = !off && on >> bit & 1 != 0;
                feature.llvm.filter(|_| on || off).map(|name| (on, name))
            })
    }

    /// LLVM's name of the `arch=` processor; a processor LLVM does not know
    /// stands as baseline x86-64, whose features the feature list completes.
    pub(crate) fn llvm_cpu(&self) -> Option<&'static str> {
        self.cpu
            .map(|row| PROCESSORS[usize::from(row)].llvm.unwrap_or("x86-64"))
    }

    /// LLVM's name of the `tune=` processor, if LLVM knows it.
    pub(crate) fn llvm_tune(&self) -> Option<&'static str> {
        self.tune
            .and_then(|row| PROCESSORS[usize::from(row)].llvm_tune)
    }

    /// The names the IR text gives these: each feature on or off, with `+`
    /// or `-`, and `arch=` and `tune=` with their processor names.
    pub(crate) fn parts(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let (enabled, disabled) = (self.enabled, self.disabled);
        let features = FEATURES
            .iter()
            .enumerate()
            .filter_map(move |(bit, feature)| {
                if enabled >> bit & 1 != 0 {
                    Some(("+", feature.name))
                } else if disabled >> bit & 1 != 0 {
                    Some(("-", feature.name))
                } else {
                    None
                }
            });
        let cpu = self
            .cpu
            .map(|row| ("arch=", PROCESSORS[usize::from(row)].name));
        let tune = self
            .tune
            .map(|row| ("tune=", PROCESSORS[usize::from(row)].name));
        features.chain(cpu).chain(tune)
    }

    /// Adds one of [`Self::parts`] back, as the IR parser reads it, or says
    /// it names nothing.
    pub(crate) fn add_part(&mut self, sign: &str, name: &str) -> bool {
        let row = |name: &str| {
            PROCESSORS
                .iter()
                .position(|processor| processor.name == name)
                .and_then(|row| u8::try_from(row).ok())
        };
        match sign {
            | "arch=" => self.cpu = row(name),
            | "tune=" => self.tune = row(name),
            | "+" | "-" => {
                let Some(bit) = FEATURES.iter().position(|feature| feature.name == name) else {
                    return false;
                };
                // IR text names LLVM's features, each with what LLVM
                // implies with it.
                if sign == "+" {
                    self.enabled |= 1 << bit | processors::llvm::IMPLIES[bit];
                } else {
                    self.disabled |= 1 << bit;
                }
                return true;
            },
            | _ => return false,
        }
        row(name).is_some()
    }
}

/// The parts of a `target` attribute's `text`: Clang trims each and skips
/// none, while GCC takes each as written and stops at a trailing comma.
fn parts(text: &str, clang: bool) -> impl Iterator<Item = &str> {
    let trailing = !clang && text.ends_with(',');
    let text = if trailing {
        &text[..text.len() - 1]
    } else {
        text
    };
    text.split(',')
        .map(move |part| if clang { part.trim() } else { part })
        .filter(move |_| clang || !text.is_empty())
}

/// The processor `name` after `arch=` or `tune=`, which Clang trims.
fn processor_name(name: &str, clang: bool) -> &str {
    if clang { name.trim() } else { name }
}

/// The row of the processor `name`, if the compiler of `clang` takes it after
/// `arch=` (or `tune=`, with `tune`).
fn processor(name: &str, clang: bool, tune: bool) -> Option<u8> {
    let compiler = usize::from(clang);
    PROCESSORS
        .iter()
        .position(|processor| {
            processor.name == name
                && if tune {
                    processor.tune[compiler]
                } else {
                    processor.arch[compiler]
                }
        })
        .and_then(|row| u8::try_from(row).ok())
}

/// What the compiler of `clang` finds wrong with a `target` attribute's
/// `text`: everything GCC refuses, in order, or the one thing for which Clang
/// ignores the attribute. A whole text of `default`, which names the default
/// version of a multiversioned function, is the caller's to handle.
pub(crate) fn target_attribute_faults(
    text: &str,
    clang: bool,
) -> impl Iterator<Item = TargetFault<'_>> + '_ {
    let text = text.split('\0').next().unwrap_or(text);
    // GCC reads each pragma's line on its own.
    let gcc = (!clang)
        .then(|| text.split('\n').flat_map(gcc_faults))
        .into_iter()
        .flatten();
    clang
        .then(|| clang_fault(text))
        .flatten()
        .into_iter()
        .chain(gcc)
}

/// Clang's `checkTargetAttr`: `fpmath=` anywhere, then an unknown processor,
/// tune processor, a repeated `arch=` or `tune=`, and the first unknown
/// feature, as `TargetInfo::parseTargetAttr` splits the text.
fn clang_fault(text: &str) -> Option<TargetFault<'_>> {
    if text.contains("fpmath=") {
        return Some(TargetFault::Unsupported("fpmath="));
    }
    let (mut cpu, mut tune, mut duplicate) = (None, None, None);
    for part in parts(text, true) {
        for (prefix, slot) in [("arch=", &mut cpu), ("tune=", &mut tune)] {
            if let Some(value) = part.strip_prefix(prefix) {
                if slot.is_some() {
                    duplicate = duplicate.or(Some(prefix));
                } else {
                    *slot = Some(value.trim());
                }
            }
        }
    }
    if let Some(cpu) = cpu.filter(|cpu| !cpu.is_empty() && processor(cpu, true, false).is_none()) {
        return Some(TargetFault::UnknownCpu(cpu));
    }
    if let Some(tune) =
        tune.filter(|tune| !tune.is_empty() && processor(tune, true, true).is_none())
    {
        return Some(TargetFault::UnknownTune(tune));
    }
    if let Some(prefix) = duplicate {
        return Some(TargetFault::Duplicate(prefix));
    }
    parts(text, true)
        .filter(|part| !part.starts_with("arch=") && !part.starts_with("tune="))
        .map(|part| match part.split_once('-') {
            | Some(("no", name)) => name,
            | _ => part,
        })
        .find(|&name| !known(name, true) && !matches!(name, "general-regs-only" | "prefer-256-bit"))
        .map(TargetFault::Unsupported)
}

/// GCC's `ix86_valid_target_attribute_inner_p`, then the processors that
/// `ix86_option_override_internal` refuses.
fn gcc_faults(text: &str) -> impl Iterator<Item = TargetFault<'_>> + '_ {
    let mut seen = [false; 2];
    let parsed = parts(text, false).filter_map(move |part| {
        let name = part.strip_prefix("no-").unwrap_or(part);
        for (slot, prefix) in ["arch=", "tune="].into_iter().enumerate() {
            if let Some(value) = name.strip_prefix(prefix) {
                if value.is_empty() {
                    return Some(TargetFault::UnknownArgument(part));
                }
                if seen[slot] {
                    return Some(TargetFault::AlreadySpecified(part));
                }
                seen[slot] = true;
                return None;
            }
        }
        if let Some(value) = name.strip_prefix("fpmath=") {
            return (!matches!(value, "sse" | "387" | "sse+387" | "387+sse" | "both"))
                .then_some(TargetFault::UnknownValue(part));
        }
        if let Some(value) = name.strip_prefix("prefer-vector-width=") {
            return (!matches!(value, "128" | "256" | "512" | "none"))
                .then_some(TargetFault::UnknownValue(part));
        }
        if name == "general-regs-only" {
            return (name != part).then_some(TargetFault::NegatedForm("general-regs-only"));
        }
        (!known(name, false) && !GCC_OPTIONS.contains(&name))
            .then_some(TargetFault::UnknownArgument(part))
    });
    let mut first = [true; 2];
    let processors = parts(text, false).filter_map(move |part| {
        let name = part.strip_prefix("no-").unwrap_or(part);
        for (slot, prefix) in ["arch", "tune"].into_iter().enumerate() {
            if let Some(value) = name
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_prefix('='))
                .filter(|value| !value.is_empty())
            {
                let valid = processor(value, false, slot == 1).is_some();
                let report = first[slot] && !valid;
                first[slot] = false;
                return report.then_some(TargetFault::BadValue(prefix, value));
            }
        }
        None
    });
    parsed.chain(processors)
}

/// The options GCC takes in an attribute that bcc has nothing to do for:
/// they choose code, not instructions it may use.
const GCC_OPTIONS: [&str; 8] = [
    "align-stringops",
    "cld",
    "fancy-math-387",
    "ieee-fp",
    "inline-all-stringops",
    "inline-stringops-dynamically",
    "recip",
    "relax-cmpxchg-loop",
];

/// Whether `name` is a feature the compiler of `clang` knows.
fn known(name: &str, clang: bool) -> bool {
    name == "sse4"
        || (BASELINE.contains(&name) && (clang || name != "x87"))
        || FEATURES
            .iter()
            .any(|feature| feature.name == name && if clang { feature.clang } else { feature.gcc })
}

/// Why a compiler does not take a `target` attribute's text, in its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetFault<'t> {
    /// Clang: a part it does not know, so it ignores the attribute.
    Unsupported(&'t str),
    /// Clang: an `arch=` processor it does not know.
    UnknownCpu(&'t str),
    /// Clang: a `tune=` processor it does not know.
    UnknownTune(&'t str),
    /// Clang: a second `arch=` or `tune=`.
    Duplicate(&'static str),
    /// GCC: a part it does not know.
    UnknownArgument(&'t str),
    /// GCC: a second `arch=` or `tune=`.
    AlreadySpecified(&'t str),
    /// GCC: an `fpmath=` or `prefer-vector-width=` value it does not know.
    UnknownValue(&'t str),
    /// GCC: `no-general-regs-only`.
    NegatedForm(&'static str),
    /// GCC: a processor `arch` or `tune` does not take.
    BadValue(&'static str, &'t str),
}

impl TargetFault<'_> {
    /// Whether the compiler refuses the program, as GCC does, rather than
    /// ignoring the attribute with a warning, as Clang does.
    pub(crate) const fn is_error(self) -> bool {
        !matches!(
            self,
            Self::Unsupported(_) | Self::UnknownCpu(_) | Self::UnknownTune(_) | Self::Duplicate(_)
        )
    }
}

impl fmt::Display for TargetFault<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const IGNORED: &str = "in the 'target' attribute string; 'target' attribute ignored";
        match *self {
            | Self::Unsupported(part) => write!(f, "unsupported '{part}' {IGNORED}"),
            | Self::UnknownCpu(cpu) => write!(f, "unknown CPU '{cpu}' {IGNORED}"),
            | Self::UnknownTune(cpu) => write!(f, "unknown tune CPU '{cpu}' {IGNORED}"),
            | Self::Duplicate(prefix) => write!(f, "duplicate '{prefix}' {IGNORED}"),
            | Self::UnknownArgument(part) =>
                write!(f, "attribute 'target' argument '{part}' is unknown"),
            | Self::AlreadySpecified(part) => write!(
                f,
                "attribute value '{part}' was already specified in 'target' attribute"
            ),
            | Self::UnknownValue(part) => write!(
                f,
                "attribute value '{part}' is unknown in 'target' attribute"
            ),
            | Self::NegatedForm(name) => write!(
                f,
                "pragma or attribute 'target(\"{name}\")' does not allow a negated form"
            ),
            | Self::BadValue(prefix, value) => write!(
                f,
                "bad value '{value}' for 'target(\"{prefix}=\")' attribute"
            ),
        }
    }
}

/// What an option this file reads and its opposite have in common, so that the
/// later one overrides the earlier. `-msse4` and `-mno-sse4` aren't opposites
/// in GCC; in Clang they are `-msse4.2` and `-mno-sse4.1`.
fn opposite_family(option: &str, clang: bool) -> Option<(&str, bool)> {
    // The place a driver gave a `-mG` that bcc does not implement.
    if let Some(feature) = option.strip_prefix(RESTORED_FEATURE) {
        return Some((feature, false));
    }
    let name = option.strip_prefix("-m")?;
    let (negative, feature) = match name.strip_prefix("no-") {
        | Some(feature) => (true, feature),
        | None => (false, name),
    };
    if find(feature, COMMAND_LINE_MASK).is_none() && !turns_on_avx(feature) {
        // Any other feature's `-mG` and `-mno-G` are opposites too.
        return find_off(feature, DISABLED).map(|_| (feature, false));
    }
    Some(match (feature, clang, negative) {
        | ("sse4", true, true) => ("sse4.1", false),
        | ("sse4", true, false) => ("sse4.2", false),
        | ("sse4", false, _) => ("sse4", negative),
        | _ => (feature, false),
    })
}

/// The features that need `bit` in the compiler of `compiler`.
fn what_needs(bit: u128, compiler: usize) -> u128 {
    FEATURES
        .iter()
        .enumerate()
        .filter(|(_, feature)| feature.needs[compiler] & bit != 0)
        .fold(0, |needing, (index, _)| needing | 1 << index)
}

/// The table row of the feature with the single bit `bit`.
const fn index(bit: u128) -> usize {
    bit.trailing_zeros() as usize
}

/// The names of the baseline processor, which `unimplemented.rs` also ignores
/// without a warning.
const BASELINE_ARCHITECTURES: [&str; 5] = ["x86-64", "x86-64-v1", "k8", "opteron", "athlon64"];

/// Whether the `-m` option `name`, outside the table, turns on AVX in GCC 14 or
/// Clang: `-dM -E` defines `__AVX__` for these in at least one of them. GCC's
/// `-mavx256-split-unaligned-*` only tune code, and its `-msse5` is `-mavx`.
fn turns_on_avx(name: &str) -> bool {
    (name.starts_with("avx") && !name.starts_with("avx256-split-unaligned-"))
        || matches!(
            name,
            "amx-avx512"
                | "fma4"
                | "sha512"
                | "sm3"
                | "sm4"
                | "sse5"
                | "vaes"
                | "vpclmulqdq"
                | "xop"
        )
}

/// The bytes of several slices in order.
trait ConcatBytes {
    fn concat_bytes(self) -> impl Iterator<Item = u8>;
}

impl<const N: usize> ConcatBytes for [&[u8]; N] {
    fn concat_bytes(self) -> impl Iterator<Item = u8> {
        self.into_iter().flatten().copied()
    }
}

/// The feature of `allowed` that `-m` or an attribute part `name` turns on.
/// `sse4` is the newer of the two.
fn find(name: &str, allowed: u128) -> Option<u128> {
    let name = match name {
        | "sse4" => "sse4.2",
        | other => other,
    };
    FEATURES
        .iter()
        .position(|feature| feature.name == name)
        .map(|index| 1 << index)
        .filter(|bit| allowed & bit != 0)
}

/// The feature `no-` followed by `name` turns off. `no-sse4` is the older of
/// the two.
fn find_off(name: &str, allowed: u128) -> Option<u128> {
    find(if name == "sse4" { "sse4.1" } else { name }, allowed)
}

/// Whether `text` is an option this table implements, rather than the options
/// [`X86Features::apply`] only notes: the `-m` options of [`COMMAND_LINE`]'s
/// features, and the `-mno-` option of every feature ([`DISABLED`]).
pub(crate) fn is_feature_option(text: &str) -> bool {
    matches!(text, "-mcx16" | "-mno-cx16")
        || is_processor_option(text)
        || text.strip_prefix(MSVC_ARCH).is_some_and(is_msvc_arch)
        || text
            .strip_prefix("-m")
            .and_then(|name| find(name, COMMAND_LINE_MASK))
            .is_some()
        || text
            .strip_prefix("-mno-")
            .and_then(|name| find_off(name, DISABLED))
            .is_some()
}

/// Whether `text` is a `-mno-` option of a feature beyond [`COMMAND_LINE`],
/// which only some of the compilers take: GCC has no `-mno-egpr`, nor
/// Clang `-mno-abm` ([`is_feature_option`]).
pub(crate) fn is_feature_disable_only(text: &str) -> bool {
    text.strip_prefix("-mno-").is_some_and(|name| {
        find_off(name, DISABLED).is_some() && find_off(name, COMMAND_LINE_MASK).is_none()
    })
}

/// Whether the compiler of `clang` takes `text`, a [`is_feature_disable_only`]
/// option, as `scripts/measure_x86_processors.py` measured
/// (`processors::disables`): GCC 14 takes `-mno-avx512er`, which GCC 15's
/// driver no longer lists, and not `-mno-avx10.2`, which it does; Clang 23
/// takes `-mno-3dnow` and not `-mno-egpr`.
pub(crate) fn has_disabled_feature(text: &str, clang: bool) -> bool {
    text.strip_prefix("-mno-")
        .is_some_and(|name| processors::disables(clang).contains(&name))
}

/// What `-mG` gives back ([`X86Features::restore`]): G and what it needs,
/// for a feature bcc does not implement.
fn restored_bits(name: &str, clang: bool) -> u128 {
    find(name, DISABLED & !COMMAND_LINE_MASK).map_or(0, |bit| {
        bit | FEATURES[index(bit)].needs[usize::from(clang)]
    })
}

/// The [`RESTORED_FEATURE`] option a driver gives bcc in the place of
/// `text`, a `-mG` of a feature that bcc does not implement and its compiler
/// takes, so that bcc reads G's place among the `-mno-` options
/// ([`X86Features::restore`]).
pub(crate) fn restored_feature_option(text: &str) -> Option<&str> {
    text.strip_prefix("-m")
        .filter(|name| !name.starts_with("no-"))
        .filter(|name| find(name, DISABLED & !COMMAND_LINE_MASK).is_some())
}

/// Whether `text` names a processor: `-march=`, `-mtune=` or `-mcpu=`, which
/// [`processor_option_fault`] checks for the identity's compiler.
pub(crate) fn is_processor_option(text: &str) -> bool {
    ["-march=", "-mtune=", "-mcpu="]
        .iter()
        .any(|prefix| text.starts_with(prefix))
}

/// How the compiler of `clang` reports a processor option for an x86-64
/// target, if it reports it ([`processor_fault`]).
pub(crate) fn processor_option_fault(text: &str, clang: bool) -> Option<ProcessorFault<'_>> {
    let (switch, name) = ["-march=", "-mtune=", "-mcpu="]
        .into_iter()
        .find_map(|prefix| Some((prefix, text.strip_prefix(prefix)?)))?;
    processor_fault(switch, name, clang)
}

/// How a compiler reports a processor option, `switch` (`-march=`,
/// `-mtune=` or `-mcpu=`) with `name`.
pub(crate) struct ProcessorFault<'a> {
    switch:            &'a str,
    name:              &'a str,
    clang:             bool,
    kind:              FaultKind,
    /// An error rather than a warning.
    pub(crate) error:  bool,
    /// The driver reports it (`gcc:`), rather than the compiler proper
    /// (GCC's `cc1:`, Clang's front end, which names neither).
    pub(crate) driver: bool,
}

#[derive(Clone, Copy)]
enum FaultKind {
    /// Clang refuses `-mcpu=` for x86.
    ClangMcpu,
    /// GCC's driver warns of its deprecated `-mcpu=`.
    GccMcpu,
    /// GCC's driver: no name after the switch.
    Missing,
    /// A build without LLVM cannot tell the host's processor.
    NoHost,
    /// The compiler's table refuses the name, or warns of it.
    Choice(processors::Choice),
}

/// The fault of `switch` with `name` under the compiler of `clang`, if it
/// has one: Clang's "unknown target CPU" and its unsupported `-mcpu=`; GCC's
/// "bad value", a processor only `-mtune=` takes or one without x86-64, a
/// deprecated processor, its deprecated `-mcpu=` (which reads as `-mtune=`,
/// whose own fault the caller reports too) and a missing name, which Clang
/// takes as no processor at all. `native` in a build without LLVM, which
/// cannot tell the host's processor, is refused by name rather than taken
/// as the baseline.
pub(crate) fn processor_fault<'a>(
    switch: &'a str,
    name: &'a str,
    clang: bool,
) -> Option<ProcessorFault<'a>> {
    use processors::Choice;
    let tune = switch != "-march=";
    let fault = |kind, error, driver| {
        Some(ProcessorFault {
            switch,
            name,
            clang,
            kind,
            error,
            driver,
        })
    };
    if switch == "-mcpu=" {
        return if clang {
            fault(FaultKind::ClangMcpu, true, true)
        } else {
            fault(FaultKind::GccMcpu, false, true)
        };
    }
    if name.is_empty() {
        return if clang {
            None
        } else {
            fault(FaultKind::Missing, true, true)
        };
    }
    if name == "native" {
        return if cfg!(feature = "native") {
            None
        } else {
            fault(FaultKind::NoHost, true, false)
        };
    }
    let choice = processors::choice(name, clang, tune);
    match choice {
        | Choice::Macros(_) if processors::warning(name, clang, tune).is_none() => None,
        // GCC's deprecated processors (`knl`) and `-mtune=x86-64`.
        | Choice::Macros(_) => fault(FaultKind::Choice(choice), false, false),
        | _ => fault(FaultKind::Choice(choice), true, false),
    }
}

impl ProcessorFault<'_> {
    /// GCC driver's error for `switch` without a name.
    pub(crate) const fn missing(switch: &str) -> ProcessorFault<'_> {
        ProcessorFault {
            switch,
            name: "",
            clang: false,
            kind: FaultKind::Missing,
            error: true,
            driver: true,
        }
    }

    /// The note that follows the message: the valid names, after an unknown
    /// one.
    pub(crate) fn note(&self) -> Option<impl fmt::Display + '_> {
        let tune = self.switch != "-march=";
        matches!(self.kind, FaultKind::Choice(processors::Choice::Unknown)).then(move || {
            fmt::from_fn(move |f| {
                let valid = processors::valid(self.clang, tune);
                if self.clang {
                    write!(f, "valid target CPU values are: {valid}")
                } else {
                    write!(
                        f,
                        "valid arguments to '{}' switch are: {valid}",
                        self.switch
                    )
                }
            })
        })
    }
}

impl fmt::Display for ProcessorFault<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use processors::Choice;
        let (switch, name) = (self.switch, self.name);
        let tune = switch != "-march=";
        match self.kind {
            | FaultKind::ClangMcpu => f.write_str("unsupported option '-mcpu=' for target"),
            | FaultKind::GccMcpu =>
                f.write_str("'-mcpu=' is deprecated; use '-mtune=' or '-march=' instead"),
            | FaultKind::Missing => write!(f, "missing argument to '{switch}'"),
            | FaultKind::NoHost => write!(
                f,
                "'{switch}native' is not supported: the host processor is not known to this build"
            ),
            | FaultKind::Choice(_) if self.clang => write!(f, "unknown target CPU '{name}'"),
            | FaultKind::Choice(Choice::Macros(_)) =>
                f.write_str(processors::warning(name, self.clang, tune).unwrap_or_default()),
            | FaultKind::Choice(Choice::TuneOnly) =>
                write!(f, "'{name}' CPU can be used only for '-mtune=' switch"),
            | FaultKind::Choice(Choice::NotX86_64) =>
                f.write_str("CPU you selected does not support x86-64 instruction set"),
            | FaultKind::Choice(Choice::Unknown) =>
                write!(f, "bad value '{name}' for '{switch}' switch"),
        }
    }
}

/// LLVM's name for the processor running the compiler, which `-march=native`
/// names in the macros as the reference compilers do, read once.
#[cfg(feature = "native")]
fn native_name() -> Option<&'static str> {
    static NAME: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    *NAME.get_or_init(|| {
        // SAFETY: LLVM returns a message the caller disposes of.
        let message = unsafe { llvm_sys::target_machine::LLVMGetHostCPUName() };
        if message.is_null() {
            return None;
        }
        // SAFETY: The message is a NUL-terminated string LLVM owns until it
        // is disposed of below.
        let name = unsafe { CStr::from_ptr(message) }.to_str().ok();
        // Keep the name as the table's, which outlives the message.
        let known = name.and_then(|name| {
            processors::row(name, true).map(|row| processors::get(row, true).name)
        });
        // SAFETY: The message came from LLVM and is disposed of once.
        unsafe {
            llvm_sys::core::LLVMDisposeMessage(message);
        }
        known
    })
}

/// Without LLVM (the explorer) the host processor has no name, and
/// `-march=native` keeps the base processor macros.
#[cfg(not(feature = "native"))]
const fn native_name() -> Option<&'static str> {
    None
}

/// The features of the processor running the compiler.
#[cfg(target_arch = "x86_64")]
fn native() -> u128 {
    let mut features = 0;
    for (found, bit) in [
        (std::is_x86_feature_detected!("sse3"), SSE3),
        (std::is_x86_feature_detected!("ssse3"), SSSE3),
        (std::is_x86_feature_detected!("sse4.1"), SSE4_1),
        (std::is_x86_feature_detected!("sse4.2"), SSE4_2),
        (std::is_x86_feature_detected!("popcnt"), POPCNT),
        (std::is_x86_feature_detected!("avx"), AVX),
        (std::is_x86_feature_detected!("avx2"), AVX2),
        (std::is_x86_feature_detected!("fma"), FMA),
        (std::is_x86_feature_detected!("f16c"), F16C),
        (std::is_x86_feature_detected!("bmi1"), BMI),
        (std::is_x86_feature_detected!("bmi2"), BMI2),
        (std::is_x86_feature_detected!("lzcnt"), LZCNT),
        (std::is_x86_feature_detected!("movbe"), MOVBE),
        (std::is_x86_feature_detected!("aes"), AES),
        (std::is_x86_feature_detected!("pclmulqdq"), PCLMUL),
        (std::is_x86_feature_detected!("xsave"), XSAVE),
        (std::is_x86_feature_detected!("rdrand"), RDRND),
        (std::is_x86_feature_detected!("rdseed"), RDSEED),
        (std::is_x86_feature_detected!("sha"), SHA),
        (std::is_x86_feature_detected!("adx"), ADX),
        (std::is_x86_feature_detected!("xsaveopt"), XSAVEOPT),
        (std::is_x86_feature_detected!("xsavec"), XSAVEC),
        (std::is_x86_feature_detected!("xsaves"), XSAVES),
        (std::is_x86_feature_detected!("avx512f"), AVX512F),
        (std::is_x86_feature_detected!("avx512vl"), AVX512VL),
        (std::is_x86_feature_detected!("avx512bw"), AVX512BW),
        (std::is_x86_feature_detected!("avx512dq"), AVX512DQ),
        (std::is_x86_feature_detected!("avx512cd"), AVX512CD),
        (std::is_x86_feature_detected!("avx512vbmi"), AVX512VBMI),
        (std::is_x86_feature_detected!("avx512vbmi2"), AVX512VBMI2),
        (std::is_x86_feature_detected!("avx512vnni"), AVX512VNNI),
        (std::is_x86_feature_detected!("avx512bitalg"), AVX512BITALG),
        (
            std::is_x86_feature_detected!("avx512vpopcntdq"),
            AVX512VPOPCNTDQ,
        ),
        (std::is_x86_feature_detected!("avx512ifma"), AVX512IFMA),
        (std::is_x86_feature_detected!("vpclmulqdq"), VPCLMULQDQ),
        (std::is_x86_feature_detected!("vaes"), VAES),
        (std::is_x86_feature_detected!("gfni"), GFNI),
        (std::is_x86_feature_detected!("avxvnni"), AVXVNNI),
    ] {
        if found {
            features |= bit;
        }
    }
    features | native_cpuid()
}

/// The features Rust's detection does not name, read from CPUID directly:
/// leaf 7's FSGSBASE (EBX bit 0), CLFLUSHOPT (EBX bit 23), CLWB (EBX bit 24)
/// and RDPID (ECX bit 22), and leaf 80000001H's LAHF/SAHF (ECX bit 0).
/// Intel SDM Vol. 2A, "CPUID", Table 3-8.
#[cfg(target_arch = "x86_64")]
fn native_cpuid() -> u128 {
    use std::arch::x86_64::{
        __cpuid,
        __cpuid_count,
        __get_cpuid_max,
    };
    let mut found = [(0, 0, 0); 5];
    if __get_cpuid_max(0).0 >= 7 {
        let leaf = __cpuid_count(7, 0);
        found[..4].copy_from_slice(&[
            (leaf.ebx, 0, FSGSBASE),
            (leaf.ebx, 23, CLFLUSHOPT),
            (leaf.ebx, 24, CLWB),
            (leaf.ecx, 22, RDPID),
        ]);
    }
    if __get_cpuid_max(0x8000_0000).0 >= 0x8000_0001 {
        found[4] = (__cpuid(0x8000_0001).ecx, 0, SAHF);
    }
    found
        .into_iter()
        .filter(|&(register, at, _)| register >> at & 1 == 1)
        .fold(0, |features, (_, _, bit)| features | bit)
}

/// A compiler running elsewhere can't ask an x86-64 processor.
#[cfg(not(target_arch = "x86_64"))]
const fn native() -> u128 {
    0
}

/// When GCC declares an x86 builtin (`gcc_builtins.rs`, measured from GCC
/// 14 by `scripts/generate_x86_gcc_builtin_isa.py`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GccDeclared {
    /// From the start of every translation unit.
    Always,
    /// Once any of these ISA extensions has been enabled.
    Isa(&'static [&'static str]),
    /// Never: Clang's name, which GCC lacks.
    Never,
}

/// The ISA extensions whose x86 builtins GCC has declared so far in a
/// translation unit: those of the command line, and of each `#pragma GCC
/// target` and `target` attribute it has read, since GCC declares a
/// builtin once anything enables its extension and keeps it declared
/// (`ix86_add_new_builtins` in GCC's `i386-builtins.cc`). A builtin not
/// yet declared is unknown to `__has_builtin` and an implicit declaration
/// when called.
/// GNU extension: GCC manual, "x86 Built-in Functions".
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct DeclaredIsa(u128);

impl DeclaredIsa {
    /// The extensions `features`, the command line's, enable.
    pub(crate) const fn of_command_line(features: X86Features) -> Self {
        Self(features.enabled())
    }

    /// The extensions a `target` attribute or pragma's `target` enables.
    pub(crate) const fn of_target(target: &FunctionTarget) -> Self {
        Self(target.features.enabled())
    }

    /// Both sets.
    #[must_use]
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether GCC has declared the builtin `name` by now. A name outside
    /// GCC's table (not an x86 builtin of bcc's registry) is not this
    /// rule's to decide.
    pub(crate) fn declares(self, name: &str) -> bool {
        match gcc_declared(name) {
            | None | Some(GccDeclared::Always) => true,
            | Some(GccDeclared::Never) => false,
            | Some(GccDeclared::Isa(extensions)) => extensions.iter().any(|extension| {
                FEATURES
                    .iter()
                    .position(|feature| feature.name == *extension)
                    .is_some_and(|bit| self.0 & (1 << bit) != 0)
            }),
        }
    }

    /// Whether the builtin `name` waits for an ISA extension under GCC,
    /// so that whether it is declared depends on where it is used.
    pub(crate) fn gated(name: &str) -> bool {
        matches!(gcc_declared(name), Some(GccDeclared::Isa(_)))
    }
}

/// GCC's row for the builtin `name`.
fn gcc_declared(name: &str) -> Option<GccDeclared> {
    let table = &gcc_builtins::GCC_BUILTINS;
    table
        .binary_search_by(|&(builtin, _)| builtin.cmp(name))
        .ok()
        .map(|row| table[row].1)
}

#[cfg(test)]
mod tests;
